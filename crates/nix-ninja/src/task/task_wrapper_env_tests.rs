use super::task_wrapper_env;
use rustc_hash::FxHashMap as HashMap;

const REAL: &str = "/nix/store/y5xhc2d75121ba3xjjla2qvfc08sjaai-qtwebengine-6.140.0";
const FAKE: &str = "/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-qtwebengine-6.140.0";

fn env(cmdline: &str, lto_raw: bool) -> HashMap<String, String> {
    let vars = HashMap::from_iter([
        ("NIX_LDFLAGS".to_string(), format!("-rpath {FAKE}/lib -L/x")),
        (
            "NIX_CFLAGS_COMPILE".to_string(),
            format!("-I{FAKE}/include"),
        ),
    ]);
    let restore = vec![(FAKE.to_string(), REAL.to_string())];
    task_wrapper_env(&vars, lto_raw, cmdline, &restore)
        .into_iter()
        .collect()
}

/// The subject and its control in one call: the linker flags of a lone
/// compile keep the placeholder, while the compile flags beside them are
/// still restored, so a function that stopped restoring altogether
/// fails the second assertion.
#[test]
fn a_lone_compile_keys_on_no_outer_path_through_its_linker_flags() {
    let e = env("g++ -flto=4 -c a.cc -o a.o", true);
    assert_eq!(e["NIX_LDFLAGS"], format!("-rpath {FAKE}/lib -L/x"));
    assert!(e["NIX_CFLAGS_COMPILE"].starts_with(&format!("-I{REAL}/include ")));
}

#[test]
fn a_command_that_can_link_restores_its_linker_flags() {
    for cmd in [
        "g++ -c a.cc -o a.o && g++ a.o -o prog",
        "g++ -c a.cc -o a.o; g++ a.o -o prog",
        "g++ a.cc -o prog",
        "sh -c 'g++ a.cc -o prog'",
        "g++ -c $(cat files) -o a.o",
        "g++ -- -c a.cc -o a.o",
        "g++ -c a.cc -o a.o & g++ a.o -o prog",
        "g++ -c a.cc -o a.o <(true)",
        "g++ -c a.cc -o a.o >(true)",
    ] {
        let e = env(cmd, true);
        assert_eq!(e["NIX_LDFLAGS"], format!("-rpath {REAL}/lib -L/x"), "{cmd}");
    }
}

#[test]
fn off_the_raw_arm_nothing_is_restored() {
    let e = env("g++ -c a.cc -o a.o", false);
    assert_eq!(e["NIX_LDFLAGS"], format!("-rpath {FAKE}/lib -L/x"));
    assert!(e["NIX_CFLAGS_COMPILE"].starts_with(&format!("-I{FAKE}/include ")));
}
