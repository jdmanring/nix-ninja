//! A name the compiler wrapper's own flags hold is one the walk cannot
//! settle. The wrapper reads `NIX_CFLAGS_COMPILE` and its per-target forms
//! after the command line, so a macro an `#include` names may have a value
//! there that no file of the walk and no word of the command shows.
//!
//! The flags are read once for a process, so each value is asked in one of its
//! own: this test runs itself again with the variable set.

use deps_infer::c_include_parser::{retrieve_c_includes_checked, Scan};

const EXPECTED: &str = "NN_TEST_NAME_IS_DEFINED";

#[test]
fn a_name_in_the_wrappers_flags_is_not_settled_by_the_walk() {
    if let Ok(defined) = std::env::var(EXPECTED) {
        return with_the_flags_of_this_process(defined == "yes");
    }
    let names_it = "-DCONFIG_H=<b.h> -DBODY_H=<b.h>";
    for (var, flags, defined) in [
        ("NIX_CFLAGS_COMPILE", "-isystem /somewhere/include", "no"),
        ("NIX_CFLAGS_COMPILE", names_it, "yes"),
        ("NIX_CFLAGS_COMPILE_x86_64_unknown", names_it, "yes"),
    ] {
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .env_remove("NIX_CFLAGS_COMPILE")
            .env(var, flags)
            .env(EXPECTED, defined)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success(), "{var}={flags}: {said}");
        assert!(said.contains("1 passed"), "{said}");
    }
}

fn with_the_flags_of_this_process(defined: bool) {
    let dir = std::env::temp_dir().join(format!("nn-wrapper-flags-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    file("a.h", "");
    let dead = file("dead.c", "#ifdef CONFIG_H\n#include CONFIG_H\n#endif\n");
    let set = file("set.c", "#define BODY_H \"a.h\"\n#include BODY_H\n");
    let scan = |source: &std::path::Path| -> Scan {
        let cmd = format!("cc -c {}", source.display());
        retrieve_c_includes_checked(&cmd, [source], None).unwrap()
    };
    let (dead, set) = (scan(&dead), scan(&set));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(dead.incomplete, defined);
    let used = [("BODY_H".to_string(), "a.h".to_string())];
    assert_eq!(set.path_uses, if defined { &used[..0] } else { &used });
}
