use crate::gcc_depfile_parser::{spawn_gcc_generate_depfile, DepsConfig};
use anyhow::{anyhow, Result};
use n2::scanner;
use std::path::{Path, PathBuf};

pub fn retrieve_c_includes(cmdline: &str) -> Result<Vec<PathBuf>> {
    // A fixed /tmp name is two BUGS and one of them is silent. The driver
    // runs this from many threads at once, so a shared name means one TU
    // reads another's depfile and declares the wrong headers - wrong
    // inputs, not a crash. It is also a predictable path in a
    // world-writable directory. Unique per call, removed on the way out.
    let unique = format!(
        "nix-ninja-deps-{}-{:?}.d",
        std::process::id(),
        std::thread::current().id()
    );
    let owned = std::env::temp_dir().join(unique.replace(['(', ')', ' '], ""));
    let depfile_path: &Path = &owned;
    let _cleanup = DepfileGuard(owned.clone());

    spawn_gcc_generate_depfile(
        cmdline,
        &DepsConfig {
            output_path: depfile_path.into(),
            include_system_headers: false,
        },
    )?;

    let buf = scanner::read_file_with_nul(depfile_path)?;
    let mut scanner = scanner::Scanner::new(&buf);

    let depfile = n2::depfile::parse(&mut scanner)
        .map_err(|err| anyhow!(scanner.format_parse_error(depfile_path, err)))?;

    let mut deps: Vec<PathBuf> = Vec::new();
    for (_, values) in depfile.iter() {
        for value in values {
            deps.push(value.into());
        }
    }

    Ok(deps)
}

/// Removes the depfile however this function leaves - the early `?` returns
/// are the paths that would otherwise litter /tmp for the run's lifetime.
struct DepfileGuard(PathBuf);

impl Drop for DepfileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::retrieve_c_includes;
    use std::collections::BTreeSet;
    use std::fs;

    /// Each body preprocessed with only `ok.h` and `late.h` on disk; what the
    /// depfile lists, by file name, or None when the run failed.
    fn listed(tag: &str, body: &str) -> Option<BTreeSet<String>> {
        let d = std::env::temp_dir().join(format!("nn-mg-{tag}-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("ok.h"), "int ok;\n").unwrap();
        fs::write(d.join("late.h"), "int late;\n").unwrap();
        fs::write(d.join("a.c"), body).unwrap();
        let dir = d.display();
        let got = retrieve_c_includes(&format!("gcc -I{dir} -c {dir}/a.c -o {dir}/a.o"));
        fs::remove_dir_all(&d).unwrap();
        got.ok().map(|v| {
            v.iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .filter(|n| n != "a.c")
                .collect()
        })
    }

    fn set(names: &[&str]) -> Option<BTreeSet<String>> {
        Some(names.iter().map(|n| n.to_string()).collect())
    }

    #[test]
    fn a_header_not_generated_yet_does_not_end_the_run() {
        // The computed include sits behind the absent header.
        assert_eq!(
            listed(
                "taken",
                "#define CFG \"late.h\"\n#include \"absent.h\"\n#include CFG\n"
            ),
            set(&["absent.h", "late.h"])
        );
        // qemu's osdep.h: the computed include is in the branch not taken.
        assert_eq!(
            listed(
                "untaken",
                "#include \"ok.h\"\n#ifdef PT\n#include CFG\n#else\n#include \"absent.h\"\n#endif\n"
            ),
            set(&["ok.h", "absent.h"])
        );
    }

    #[test]
    fn a_forced_header_names_a_computed_include() {
        let _g = crate::c_include_parser::tests::scan_lock();
        let d = std::env::temp_dir().join(format!("nn-forced-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("cfg.h"), "#define HDR \"late.h\"\n").unwrap();
        fs::write(d.join("late.h"), "").unwrap();
        fs::write(d.join("a.c"), "#ifndef __linux__\n#include HDR\n#endif\n").unwrap();
        let dir = d.display();
        // Flags after the source, where a value read as a source would win.
        let got = retrieve_c_includes(&format!(
            "gcc -c {dir}/a.c -o {dir}/a.o -U__linux__ -include {dir}/cfg.h"
        ));
        fs::remove_dir_all(&d).unwrap();
        assert_eq!(got.unwrap(), ["a.c", "cfg.h", "late.h"].map(|n| d.join(n)));
    }

    #[test]
    fn a_launcher_before_the_compiler_is_stepped_over() {
        let _g = crate::c_include_parser::tests::scan_lock();
        let d = std::env::temp_dir().join(format!("nn-launcher-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("late.h"), "").unwrap();
        fs::write(d.join("a.c"), "#include \"late.h\"\n").unwrap();
        let dir = d.display();
        for launcher in [
            "ccache",
            "/nix/store/x/bin/sccache",
            "env CCACHE_DIR=/x ccache",
        ] {
            let got = retrieve_c_includes(&format!("{launcher} gcc -c {dir}/a.c -o {dir}/a.o"));
            assert_eq!(
                got.ok(),
                Some(vec![d.join("a.c"), d.join("late.h")]),
                "{launcher}"
            );
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_run_that_cannot_finish_still_fails() {
        assert_eq!(
            listed(
                "macro",
                "#include \"absent.h\"\n#include FROM_ABSENT\n#include \"late.h\"\n"
            ),
            None
        );
    }
}
