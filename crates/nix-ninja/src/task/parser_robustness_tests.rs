//! No reader may panic on what a build hands it. A panic in one takes the
//! whole driver down, and with it every edge still running, over a file or a
//! command line the driver only wanted a hint from. Each reader sees every
//! truncation, every one-character deletion and a set of awkward insertions of
//! one real sample per grammar, so an index past a cut token, or one landing
//! inside a multi-byte character, fails here.

use super::*;
use std::hint::black_box;
use std::panic::{catch_unwind, AssertUnwindSafe};

const AWKWARD: &[&str] = &[
    "\"", "'", "\\", "\n", "\0", "(", ")", "<", ">", "{", "é", "=", " ",
];

/// `sample` whole and damaged. Deterministic: a failure names its own input.
fn damaged(sample: &str) -> Vec<String> {
    let cuts: Vec<usize> = sample.char_indices().map(|(i, _)| i).collect();
    let mut all = vec![sample.to_string()];
    for &i in &cuts {
        all.push(sample[..i].to_string());
        all.push(sample[i..].to_string());
        let next = i + sample[i..].chars().next().unwrap().len_utf8();
        all.push([&sample[..i], &sample[next..]].concat());
        all.extend(
            AWKWARD
                .iter()
                .map(|a| [&sample[..i], a, &sample[i..]].concat()),
        );
    }
    all
}

type Reader<'a> = (&'static str, Box<dyn Fn(&str) + 'a>);

/// Every reader over every input, reporting each reader's first panic.
fn panics(readers: &[Reader], inputs: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (name, read) in readers {
        if let Some(i) = inputs
            .iter()
            .find(|i| catch_unwind(AssertUnwindSafe(|| read(i))).is_err())
        {
            found.push(format!("{name}: {i:?}"));
        }
    }
    found
}

macro_rules! readers {
    ($($f:ident $(($($extra:expr),*))?),* $(,)?) => {
        vec![$((stringify!($f), Box::new(|t: &str| { let _ = black_box($f(t $($(, $extra)*)?)); }) as Box<dyn Fn(&str)>)),*]
    };
}

macro_rules! argv_readers {
    ($($f:ident $(($($extra:expr),*))?),* $(,)?) => {
        vec![$((stringify!($f), Box::new(|t: &str| {
            let args: Vec<String> = t.split_whitespace().map(String::from).collect();
            let _ = black_box($f(&args $($(, $extra)*)?));
        }) as Box<dyn Fn(&str)>)),*]
    };
}

const TEXTS: &[&str] = &[
    // swig, tablegen, flatc, capnp, nasm and protoc
    "%module m\n%include <é.i>\n%import(module=\"p.q\") \"b.i\" /* c */\n%{ #include \"x.h\" %}\n",
    "include \"llvm/é.td\"\n// include \"no.td\"\ndef X : Y { let s = [{ a }]; }\n",
    "using C = import \"/capnp/é.capnp\";\n# import \"no\"\nstruct S { a @0 :Text = embed \"f\"; }\n",
    "%include 'é.asm'\nincbin \"b.bin\", 4\n%pathsearch P \"q\"\n",
    "syntax = \"proto3\";\nimport public \"a/é.proto\"; /* import \"n\"; */\nimport weak 'b.proto';\n",
    // bison and flex
    "%header \"é.h\"\n%defines\n%output=\"y.c\"\n%{\n#include \"p.h\"\n%}\n%%\ns: 'a' { $$ = 1; };\n",
    // cmake script
    "set(O \"${CMAKE_CURRENT_LIST_DIR}/é.h\") # c\ninclude(${O} OPTIONAL)\nforeach(f IN ITEMS a b)\n\
     configure_file([[a]] \"$ENV{X}/${f}\" @ONLY)\nendforeach()\nfile(ARCHIVE_CREATE OUTPUT x)\n",
    // python
    "import os, a.b as c\nfrom .p import (q,\n  r)\nX = f\"{os.environ.get('CC', 'gcc')}\" + r'é'\n\
     sys.path.insert(0, os.path.join(D, '..', \"u\"))\nsubprocess.run(['nm', x])\n",
    // shell
    "#!/bin/sh -e\nVAR=$(readlink -f \"$0\") && exec ./é/tool --x='a b' | sed s/a/b/ >out\n",
    // XML: qrc, gresource, gir, its, docbook, grd
    "<?xml version=\"1.0\"?><!-- <file>n</file> --><RCC><qresource prefix='/'>\
     <file alias=\"a\">é.png</file></qresource><xi:include href=\"b&amp;.xml\" parse='text'/></RCC>\n",
    // JSON: AutogenInfo, tsconfig
    "{\"SOURCES\":[[\"/s/é.cpp\",\"Mu\",null]],\"extends\":\"./t.json\",\"n\":1.5e3,\"u\":\"\\u00e9\"}\n",
    // toml, sass, rust, Doxyfile
    "[extra]\ncontent_files = [\"é.md\", 'b.md'] # c\nurlmap_file = \"u.js\"\n",
    "@use \"a/é\" as *; // @import \"n\";\n@import 'b', url(c.css);\n.x { color: red }\n",
    "#[path = \"é.rs\"]\nmod a; /* mod n; */ pub mod b { mod c; }\ninclude_str!(\"d.txt\");\n",
    "INPUT = a \\\n  \"é dir\" # c\n@INCLUDE = b.cfg\nGENERATE_HTML=NO\nHTML_OUTPUT += h\n",
];

#[test]
fn no_text_reader_panics_on_damaged_text() {
    let dir = Scratch::new(format!("nn-robust-text-{}", std::process::id()));
    let b = &*dir;
    let none = HashMap::new();
    let at = Path::new("/nonexistent/s.cmake");
    let mut readers = readers![
        capnp_import_names,
        cfgcmd_install_prefix,
        closing_paren,
        cmake_autogen_referenced_dirs,
        cmake_autogen_referenced_files,
        cmake_call_bodies("set"),
        cmake_composed_first_args,
        cmake_script_foreach_paths(&none),
        cmake_file_reads,
        cmake_script_referenced_paths(&none),
        cmake_set_calls,
        doxyfile_tag_value("INPUT"),
        doxyfile_tag_values,
        extract_destination,
        find_cmake_call("include"),
        flatc_include_names,
        gi_docgen_extra_names,
        gir_filelist_sources,
        grammar_directive("header"),
        grammar_directive("output"),
        gresource_file_names,
        import_line_segments,
        its_rule_targets,
        proto_imports,
        py_logical_lines,
        py_split_top,
        qml_imports,
        qrc_file_entries,
        rust_line_brace_delta,
        attr_path_value,
        sassc_import_names,
        sassc_split_commas,
        shiboken_scan,
        tablegen_include_names,
        xml_href_of,
        xml_references(true),
        child_cpu_ticks_from_stat,
        normalize_output,
        remove_frandom_seed,
        wl_file_candidates,
        rsp_tokens("a.rsp"),
        rsp_token_rebased(Path::new("/build/b")),
    ];
    readers.push((
        "py_string_literals",
        Box::new(|t| {
            black_box(py_string_literals(t).count());
        }),
    ));
    readers.push((
        "cmake_script_included_modules",
        Box::new(|t| {
            black_box(cmake_script_included_modules(at, t));
        }),
    ));
    readers.push((
        "cmake_script_included_paths",
        Box::new(|t| {
            black_box(cmake_script_included_paths(
                at,
                t,
                &none,
                Path::new("/nonexistent"),
            ));
        }),
    ));
    // swig's scanner is private to its walk, so the walk reads a file.
    readers.push((
        "swig_referenced_paths",
        Box::new(move |t| {
            fs::write(b.join("x.i"), t).unwrap();
            black_box(swig_referenced_paths(b, b, &["x.i".into()], &[]));
        }),
    ));
    type Programs = fn(&str, &mut Vec<String>);
    for (name, f) in [
        ("pycparser_cpp_program", pycparser_cpp_program as Programs),
        ("python_subprocess_programs", python_subprocess_programs),
        ("shell_programs", shell_programs),
    ] {
        readers.push((name, Box::new(move |t| f(t, &mut Vec::new()))));
    }
    let inputs: Vec<String> = TEXTS.iter().flat_map(|t| damaged(t)).collect();
    let found = panics(&readers, &inputs);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

const COMMANDS: &[&str] = &[
    "cd /b/é && /n/bin/cmake -E env A=1 /n/bin/swig -python -c++ -I../s -Iq -o w.cxx \"m n.i\"",
    "bison --header=é.h -Wno-yacc -d -o y.tab.cc -Dapi.prefix={x} ../s/y.yy && flex --header-file=l.h -ol.c l.l",
    "/n/bin/protoc -I . --proto_path=é:/s --cpp_out=:out --plugin=protoc-gen-x=./p a/b.proto || true",
    "gcc -DV='\"1 é\"' -I../inc -isystem /n/i -include pch.h -MD -MF a.o.d -o a.o -c ../a.c @r.rsp",
    "g++ -shared -Wl,-soname,libé.so.1 -Wl,--version-script=v.map -Xlinker -T -Xlinker l.ld -flto a.o -o l.so.1",
    "/n/python3 gen.py --od out --c-generate-object-manager --generate-c-code é --generate-docbook d x.xml",
    "cmake -DOUT:STRING=é -DIN=/s/a -P ../s/gen.cmake && cmake -E touch stamp && cmake -E copy_directory a b",
    "meson --internal exe --capture é.c --unpickle meson-private/p.dat -- /n/bin/tool --o=x",
    "env PYTHONPATH=/é: python3 -m a.b --rpath $ORIGIN/../l --tsconfig t.json --deps a:b --srcs x.td -I y",
    "cmake -E cmake_autogen /b/CMakeFiles/é.dir/AutogenInfo.json Release; moc @é.rsp -o moc_a.cpp a.h",
    "xsltproc --xinclude --path 'a é' -o o.xml s.xsl i.xml; valac --vapidir v --pkg gtk4 --gir X.gir a.vala",
];

#[test]
fn no_command_reader_panics_on_a_damaged_command() {
    let dir = Scratch::new(format!("nn-robust-{}", std::process::id()));
    let (b, outs) = (&*dir, [PathBuf::from("a.stamp"), PathBuf::from("out/é.c")]);
    let mut readers = readers![
        absolute_include_dirs(b),
        bison_run(b),
        bison_side_headers(b),
        bison_undeclared_writes(b, &outs),
        bison_unwritten_outputs(b, &outs),
        capnp_plugin_programs,
        cl2cpp_header_checked(b),
        codegen_output_spec(b),
        codegen_undeclared_writes(b, &outs),
        codegen_unwritten_outputs(b, &outs),
        command_names_toolchain,
        command_never_links,
        command_program,
        compile_test_says,
        compiler_assignment_bare_programs,
        css_js_tsconfig_writes_checked(b),
        docbookl10nhelper_writes_checked(b),
        doxygen_run(b),
        external_project_binary_dir(b),
        external_project_build_dir(b),
        assembler_file_names,
        assembler_referenced_paths(b),
        compile_search_roots,
        external_project_extract_dirs_checked(b),
        flex_undeclared_header(b, &outs),
        forced_include_seeds(b),
        gcc_toolchain_tools_named,
        gdbus_c_code_writes(&outs),
        gdbus_docbook_args,
        gdbus_docbook_interface_outputs(b, &outs),
        gdbus_unwritten_outputs(b, &outs),
        gen_dynamic_list_writes_checked(b),
        generate_frandom_seed,
        generate_grd_input_files,
        gir_included_girs,
        gresource_preprocess_programs,
        grit_resource_ids_spec,
        gtkdoc_written_outputs(b),
        ical_glib_generator_writes(b),
        include_dir_dotdots(b),
        include_dirs_as_given,
        include_dirs_named(b),
        include_dirs_quote_order,
        is_noop_command,
        katehighlightingindexer_trees_checked(b),
        ki18n_tree(b),
        libsize_report_writes(b),
        linker_arg_groups(Some("-T é.ld -o x")),
        macro_arm_include_dirs(b),
        meson_exe_wrapped,
        meson_exe_builds_with_cargo(b),
        meson_pickled_argv(b),
        names_carried_prefixed_toolchain,
        names_named_toolchain_needs_path,
        names_only_absolute_toolchain,
        particleshadergen_writes(b),
        qapi_gen_feature_writes(b, &outs),
        qrcalias_trees(b),
        qt_final_prl_paths(b),
        rewrite_ancestor_paths(b),
        rewrite_cmdline(b),
        rewrite_to_sandbox_build_dir(b),
        root_src_dir_arg,
        run_with_pythonpath_roots,
        script_bare_programs,
        shell_script_dot_paths(b),
        shell_script_relative_paths(b),
        shiboken_written_headers(&outs),
        stamped_outputs(b, &outs),
        tool_flag_bare_programs,
        undeclared_output_refusal(b),
        update_build_version_writes(b),
        uses_precompiled_header,
        vapigen_unwritten_outputs(b, &outs),
        vapigen_vapi(b),
    ];
    readers.extend(argv_readers![
        capnp_invocation,
        cmake_autogen_info_arg,
        cmake_definitions,
        cmake_script_arg,
        copied_tsconfig_files(b),
        doxygen_invocation,
        flatc_invocation,
        generate_tsconfig_bundle,
        generate_tsconfig_declaration,
        generate_tsconfig_file,
        generate_tsconfig_references,
        gi_docgen_invocation,
        gir_filelist_invocation,
        gir_filter_cmd_operands,
        gir_named_include_candidates,
        gir_positional_sources_invocation,
        glib_mkenums_invocation,
        gresource_invocation,
        kdwsdl2cpp_invocation,
        licenses_check_options,
        licenses_invocation,
        meinproc_srcdir,
        mojom_invocation,
        msgfmt_invocation,
        nasm_invocation,
        nm_property_infos_headers,
        protoc_invocation,
        protoc_wrapper_roots,
        python_module_invocation,
        rcc_invocation,
        rewritten_cd_dir,
        rst_invocation,
        rust_crate_root,
        sassc_invocation,
        shiboken_program_at,
        sphinx_invocation,
        swig_invocation,
        tablegen_invocation,
        transform_depfile_dir_operands,
        ts_library_dep_tsconfigs,
        valac_invocation,
        vapigen_invocation,
        xml_invocation,
    ]);
    let inputs: Vec<String> = COMMANDS.iter().flat_map(|c| damaged(c)).collect();
    let found = panics(&readers, &inputs);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The script is read from disk, so this one is damaged there.
#[test]
fn no_damaged_shell_script_panics_the_reader() {
    let s = Scratch::new(format!("nn-shell-damage-{}", std::process::id()));
    let script = s.join("g.sh");
    let sample = "d=$(cd \"$(dirname \"$0\")\" && pwd)\n. \"$d/é.sh\"\n\
        cat `dirname $0`/a ${0%/*}/b ${BASH_SOURCE[0]} ${d}/c \\\n> $1\n";
    fs::write(s.join("é.sh"), "").unwrap();
    let read: Vec<Reader> = vec![(
        "shell_script_relative_paths",
        Box::new(|t| {
            fs::write(&script, t).unwrap();
            black_box(shell_script_relative_paths("sh ./g.sh", &s));
        }),
    )];
    let found = panics(&read, &damaged(sample));
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The harness sees a panic, or the two tests above would pass on anything.
#[test]
fn a_panicking_reader_is_reported_with_its_input() {
    let readers: Vec<Reader> = vec![(
        "cut",
        Box::new(|t| {
            black_box(&t[1..]);
        }),
    )];
    let found = panics(&readers, &damaged("aé"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("cut: "), "{found:?}");
}

#[test]
fn no_binary_reader_panics_on_damaged_bytes() {
    let elf = fs::read(std::env::current_exe().unwrap()).unwrap();
    // The headers are what is parsed; the last bytes hold the section table.
    let mut short = elf[..4096].to_vec();
    short.extend_from_slice(&elf[elf.len() - 8192..]);
    let pickle = b"\x80\x04\x95\x10\x00\x00\x00\x00\x00\x00\x00}\x94(\x8c\x08cmd_args\x94]\x94(\x8c\x01a\x8c\x02\xc3\xa9eu.";
    let mut found = Vec::new();
    for (name, sample) in [("elf", &short[..]), ("pickle", &pickle[..])] {
        for i in 0..sample.len().min(4096) {
            for byte in [0u8, 1, 0x7f, 0xff] {
                let mut bytes = sample.to_vec();
                bytes[i] = byte;
                for b in [&bytes[..], &sample[..i]] {
                    let ok = catch_unwind(|| {
                        black_box(compressed_sections(b));
                        black_box(is_elf64_le(b));
                        black_box(meson_pickle_cmd_args(b));
                    });
                    if ok.is_err() && found.len() < 4 {
                        found.push(format!("{name} byte {i} = {byte:#x}, {} bytes", b.len()));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The include scan reads every source file of a build, the narrowing reads
/// every header, and the ninja file, depfiles and dyndep files come from tools.
#[test]
fn no_source_reader_panics_on_damaged_sources() {
    const C: &str = "\u{feff}#pragma once\r\n#  define H(x) <x/é.h> /* c */\n#include \\\n \"a é.h\" // d\n\
        ??=include H(b)\n#if __has_include(<q.h>)\n#include_next <q.h>\n#endif\n/* #include \"no.h\"\n*/\n\
        #define S R\"x(#include \"n.h\")x\"\n%:import \"i.h\"\n#embed \"d.bin\" limit(4)\n";
    const NINJA: &str = "cc = gcc # é\npool p\n  depth = 2\nrule r\n  command = $cc ${in} $$x $\n   -o $out\n\
        build a$ b.o | é.d: r c.c | h.h || o |@ v\n  pool = p\ninclude x.ninja\ndefault a$ b.o\nz = $y.d\n";
    const DEPFILE: &str = "a\\ b.o é.o: c.c \\\n  é.h d\\#.h $$x\nc.c:\n";
    const DD: &str =
        "ninja_dyndep_version = 1.0\nbuild a$ b.o | é.mod: dyndep | c.mod || d\n  restat = 1\n";
    let dir = Scratch::new(format!("nn-robust-src-{}", std::process::id()));
    let (b, n) = (&*dir, std::cell::Cell::new(0));
    let readers: Vec<Reader> = vec![
        (
            "scan_directives",
            Box::new(move |t| {
                // A new name each time: the scan is memoized by path.
                n.set(n.get() + 1);
                let f = b.join(format!("{}.c", n.get()));
                fs::write(&f, t).unwrap();
                black_box(c_include_parser::scan_directives(&f).unwrap());
                fs::remove_file(&f).unwrap();
            }),
        ),
        (
            "include_spellings",
            Box::new(|t| {
                black_box(crate::narrow::include_spellings(t.as_bytes()));
            }),
        ),
        (
            "unmodelled_directive",
            Box::new(|t| {
                black_box(crate::narrow::unmodelled_directive(t.as_bytes()));
            }),
        ),
        (
            "build.ninja",
            Box::new(|t| {
                let buf = [t.as_bytes(), b"\0"].concat();
                let mut p = n2::parse::Parser::new(&buf);
                loop {
                    match p.read() {
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => {
                            black_box(p.format_parse_error(Path::new("f"), e));
                            break;
                        }
                    }
                }
            }),
        ),
        (
            "depfile",
            Box::new(|t| {
                let buf = [t.as_bytes(), b"\0"].concat();
                let mut s = n2::scanner::Scanner::new(&buf);
                if let Err(e) = n2::depfile::parse(&mut s) {
                    black_box(s.format_parse_error(Path::new("f"), e));
                }
            }),
        ),
        (
            "parse_dyndep",
            Box::new(|t| {
                black_box(crate::dyndep::parse_dyndep(t.as_bytes()).is_ok());
            }),
        ),
    ];
    let inputs: Vec<String> = [C, NINJA, DEPFILE, DD]
        .iter()
        .flat_map(|t| damaged(t))
        .collect();
    let found = panics(&readers, &inputs);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// Text that is not UTF-8 is an error of the file, not of the driver.
#[test]
fn a_dyndep_file_that_is_not_utf8_is_refused() {
    let err = crate::dyndep::parse_dyndep(b"ninja_dyndep_version = 1\nbuild caf\xe9: dyndep\n")
        .err()
        .unwrap();
    assert_eq!(err.to_string(), "dyndep file: not UTF-8 at byte 34");
}
