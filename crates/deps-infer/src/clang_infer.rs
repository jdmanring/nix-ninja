use anyhow::{anyhow, Result};
use clang_sys::*;
use rustc_hash::FxHashSet as HashSet;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_uint, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;

struct VisitorData<'a> {
    includes: &'a mut HashSet<PathBuf>,
    tu: CXTranslationUnit,
}

fn ensure_libclang_loaded() -> Result<()> {
    if !clang_sys::is_loaded() {
        clang_sys::load().map_err(|e| anyhow!("Failed to load libclang: {}", e))?;
    }
    Ok(())
}

pub fn retrieve_c_includes(cmdline: &str, files: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    ensure_libclang_loaded()?;

    let mut all_includes = HashSet::default();

    // Build compiler arguments from cmdline once
    let args = build_clang_args(cmdline)?;

    // Initialize clang index with diagnostics suppressed and reuse it
    let index = unsafe { clang_createIndex(0, 0) };
    if index.is_null() {
        return Err(anyhow!("Failed to create clang index"));
    }

    // Each file is parsed as its own translation unit. A file libclang
    // cannot parse is an error: skipped, it would read as a file with no
    // includes, and the comparison would report a difference that is not one.
    let parsed: Result<Vec<_>> = files
        .iter()
        .map(|file| parse_file_includes(index, file, &args))
        .collect();
    unsafe {
        clang_disposeIndex(index);
    }
    for file_includes in parsed? {
        all_includes.extend(file_includes);
    }

    let mut result: Vec<PathBuf> = all_includes.into_iter().collect();
    result.sort();
    Ok(result)
}

fn build_clang_args(cmdline: &str) -> Result<Vec<CString>> {
    // Split the command line using POSIX shell semantics
    let mut cmdline_args =
        shell_words::split(cmdline).map_err(|e| anyhow!("Invalid command line syntax: {}", e))?;

    // Skip the compiler executable (first argument)
    if !cmdline_args.is_empty() {
        cmdline_args.remove(0);
    }

    // Filter out compilation-specific flags that libclang doesn't need,
    // and flags that would let a compile line run code in this process or
    // write a file while parsing:
    //   -Xclang, -load, -plugin, -add-plugin and their argument load code
    //   into the in-process clang parser;
    //   -fplugin=* and -fpass-plugin=* do the same through a joined path;
    //   -o, -MD, -MMD, -MF, -MT, -MQ write a file even under -fsyntax-only.
    // None of these affect what includes exist; they are stripped rather
    // than passed through.
    let mut filtered_args = Vec::new();
    let mut i = 0;
    while i < cmdline_args.len() {
        let arg = &cmdline_args[i];

        // Skip source files (they'll be passed separately to clang_parseTranslationUnit)
        if arg.ends_with(".cpp")
            || arg.ends_with(".c")
            || arg.ends_with(".cc")
            || arg.ends_with(".cxx")
        {
            i += 1;
            continue;
        }

        if arg == "-Xclang"
            || arg == "-load"
            || arg == "-plugin"
            || arg == "-add-plugin"
            || arg == "-o"
            || arg == "-MF"
            || arg == "-MT"
            || arg == "-MQ"
        {
            // Drop the flag and its following argument.
            i += 2;
            continue;
        }
        if arg == "-MD" || arg == "-MMD" {
            i += 1;
            continue;
        }
        if arg.starts_with("-fplugin=")
            || arg.starts_with("-fpass-plugin=")
            || arg.starts_with("-load=")
            || arg.starts_with("-plugin=")
            || arg.starts_with("-add-plugin=")
            || (arg.starts_with("-o") && arg.len() > 2)
            || arg.starts_with("-MF")
            || arg.starts_with("-MT")
            || arg.starts_with("-MQ")
        {
            i += 1;
            continue;
        }

        // Keep all other arguments (include paths, defines, warnings, etc.)
        filtered_args.push(arg.clone());
        i += 1;
    }

    // Suppress diagnostics and skip code generation: only the includes matter.
    filtered_args.push("-w".to_string()); // Suppress all warnings
    filtered_args.push("-Wno-error".to_string()); // Don't treat warnings as errors
    filtered_args.push("-fsyntax-only".to_string()); // Skip code generation

    // Convert to CStrings
    filtered_args
        .into_iter()
        .map(|arg| CString::new(arg).map_err(|e| anyhow!("Invalid argument: {}", e)))
        .collect()
}

fn parse_file_includes(
    index: CXIndex,
    file_path: &Path,
    args: &[CString],
) -> Result<HashSet<PathBuf>> {
    let mut includes = HashSet::default();

    // A Unix path is bytes, and libclang takes it as bytes: a name that is
    // not UTF-8 is still a file to parse, never a panic.
    let file_cstring = CString::new(file_path.as_os_str().as_bytes())?;

    // Convert args to pointers
    let arg_ptrs: Vec<*const c_char> = args.iter().map(|s| s.as_ptr()).collect();

    // Minimal parsing - just enough to get include information
    let tu = unsafe {
        clang_parseTranslationUnit(
            index,
            file_cstring.as_ptr(),
            arg_ptrs.as_ptr(),
            arg_ptrs.len() as i32,
            ptr::null_mut(),
            0,
            CXTranslationUnit_None,
        )
    };

    if tu.is_null() {
        return Err(anyhow!(
            "Failed to parse translation unit for {}",
            file_path.display()
        ));
    }

    // Collect all inclusions using clang_getInclusions
    let mut visitor_data = VisitorData {
        includes: &mut includes,
        tu,
    };
    unsafe {
        clang_getInclusions(
            tu,
            inclusion_visitor,
            &mut visitor_data as *mut VisitorData as *mut c_void,
        );
    }

    // Cleanup
    unsafe {
        clang_disposeTranslationUnit(tu);
    }

    Ok(includes)
}

extern "C" fn inclusion_visitor(
    file: CXFile,
    _inclusion_stack: *mut CXSourceLocation,
    _include_len: c_uint,
    client_data: CXClientData,
) {
    if file.is_null() {
        return;
    }

    let visitor_data = unsafe { &mut *(client_data as *mut VisitorData) };

    unsafe {
        // Check if this is a system header using clang's built-in functionality
        let location = clang_getLocationForOffset(visitor_data.tu, file, 0);
        if clang_Location_isInSystemHeader(location) != 0 {
            return; // Skip system headers
        }

        let file_name = clang_getFileName(file);
        let file_name_ptr = clang_getCString(file_name);
        if !file_name_ptr.is_null() {
            // As bytes, like the path parsed: a header whose name is not
            // UTF-8 is still an include.
            let bytes = CStr::from_ptr(file_name_ptr).to_bytes();
            visitor_data
                .includes
                .insert(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)));
        }
        clang_disposeString(file_name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arg_strings(cmdline: &str) -> Vec<String> {
        build_clang_args(cmdline)
            .unwrap()
            .into_iter()
            .map(|a| a.to_str().unwrap().to_string())
            .collect()
    }

    /// A Unix path is bytes: a source and a header whose names are not UTF-8
    /// are parsed and found. A file libclang cannot read is an error, never
    /// a file with no includes. Needs a loadable libclang (`LIBCLANG_PATH`);
    /// the `nix-ninja-clang` flake check provides one.
    #[test]
    fn a_name_that_is_not_utf8_is_scanned_and_an_unreadable_file_is_an_error() {
        let _g = crate::c_include_parser::tests::scan_lock();
        use std::ffi::OsStr;
        let d = std::env::temp_dir().join(format!("nn-clang-bytes-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let src = d.join(OsStr::from_bytes(b"a\xff.c"));
        let hdr = d.join(OsStr::from_bytes(b"b\xff.h"));
        std::fs::write(&hdr, "int b;\n").unwrap();
        std::fs::write(&src, b"#include \"b\xff.h\"\nint a;\n").unwrap();
        let got = std::panic::catch_unwind(|| retrieve_c_includes("cc -c a.c", vec![src.clone()]));
        let missing = retrieve_c_includes("cc -c a.c", vec![d.join("absent.c")]);
        std::fs::remove_dir_all(&d).unwrap();
        let got = got.expect("no panic").expect("parsed");
        assert!(got.contains(&hdr), "{got:?}");
        assert!(missing.is_err(), "{missing:?}");
    }

    #[test]
    fn plugin_and_output_flags_are_stripped_and_scan_flags_kept() {
        // A meson-shaped compile line carrying each stripped flag form,
        // joined output forms included, plus the scan flags that must
        // survive untouched.
        let joined = [
            "c++ -Ihello.p -I. -I/source/hello -D_GLIBCXX_ASSERTIONS=1",
            "-D_FILE_OFFSET_BITS=64 -std=c++14 -fdiagnostics-color=always",
            "-Xclang -ast-dump -load /evil/plugin.so -plugin /evil/p.so",
            "-add-plugin foo -fplugin=/evil/f.so -fpass-plugin=/evil/g.so",
            "-o hello.p/main.cpp.o -ohello2.o -MF hello.p/main.cpp.o.d -MFx.d",
            "-MT hello.p/main.cpp.o -MTx.o -MQ hello.p/main.cpp.o -MQx.o",
            "-MD -MMD -isystem /dep/include -include /force/header.h",
            "-I=/eqdir -DNAME=value -c main.cpp",
        ]
        .join(" ");
        let meson = joined.as_str();
        let kept = arg_strings(meson);
        for bad in [
            "-Xclang",
            "-ast-dump",
            "-load",
            "/evil/plugin.so",
            "-plugin",
            "/evil/p.so",
            "-add-plugin",
            "foo",
            "-fplugin=/evil/f.so",
            "-fpass-plugin=/evil/g.so",
            "-o",
            "hello.p/main.cpp.o",
            "-ohello2.o",
            "-MF",
            "hello.p/main.cpp.o.d",
            "-MFx.d",
            "-MT",
            "hello.p/main.cpp.o",
            "-MTx.o",
            "-MQ",
            "hello.p/main.cpp.o",
            "-MQx.o",
            "-MD",
            "-MMD",
            "main.cpp",
        ] {
            assert!(
                !kept.iter().any(|a| a == bad),
                "flag {bad} survived: {kept:?}"
            );
        }
        for prefix in [
            "-Xclang",
            "-load",
            "-plugin",
            "-add-plugin",
            "-fplugin=",
            "-fpass-plugin=",
        ] {
            assert!(
                !kept.iter().any(|a| a.starts_with(prefix)),
                "flag starting {prefix} survived: {kept:?}"
            );
        }
        for good in [
            "-Ihello.p",
            "-I.",
            "-I/source/hello",
            "-I=/eqdir",
            "-D_GLIBCXX_ASSERTIONS=1",
            "-D_FILE_OFFSET_BITS=64",
            "-DNAME=value",
            "-std=c++14",
            "-isystem",
            "/dep/include",
            "-include",
            "/force/header.h",
            "-w",
            "-Wno-error",
            "-fsyntax-only",
        ] {
            assert!(kept.iter().any(|a| a == good), "flag {good} lost: {kept:?}");
        }
    }
}
