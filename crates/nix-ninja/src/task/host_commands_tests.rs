use super::{host_commands, needs_no_chroot, StoreDir};
use std::path::Path;

const METAL: &str = "/var/run/com.apple.security.cryptexd/mnt/Metal.xctoolchain/usr/bin/metal";
const CLANG: &str = "/nix/store/0c0dpqbqhn4wpp0a1cyl9iw7wl0m5c5x-clang-wrapper-21.1.8/bin/clang++";

fn store() -> StoreDir {
    StoreDir::new(Path::new("/nix/store")).unwrap()
}

#[test]
fn only_absolute_programs_outside_the_store_and_tree_count() {
    let b = Path::new("/build/source/build");
    let s = store();
    assert_eq!(
        host_commands(&s, b, &format!("{METAL} -c k.metal -o k.air")),
        [METAL]
    );
    assert!(host_commands(&s, b, &format!("{CLANG} -c a.cc")).is_empty());
    assert!(host_commands(&s, b, "clang++ -c a.cc").is_empty());
    assert!(host_commands(&s, b, "../gen.sh out.h").is_empty());
    assert!(host_commands(&s, b, "/build/source/tools/gen.sh out.h").is_empty());
    // A climb is judged where it lands, for the store as for the tree.
    let climbed_store = "/build/../nix/store/0c0dpqbqhn4wpp0a1cyl9iw7wl0m5c5x-clang/bin/clang";
    assert!(host_commands(&s, b, &format!("{climbed_store} -c a.cc")).is_empty());
    let past_root = "/build/../../nix/store/0c0dpqbqhn4wpp0a1cyl9iw7wl0m5c5x-clang/bin/clang";
    assert!(host_commands(&s, b, &format!("{past_root} -c a.cc")).is_empty());
    let out_of_store = "/nix/store/../../usr/bin/ld";
    assert_eq!(
        host_commands(&s, b, &format!("{out_of_store} -o a")),
        [out_of_store]
    );
}

// Every segment of a composed command, past CMake's guards and `cd`.
#[test]
fn a_host_program_anywhere_in_a_composed_command_counts() {
    let b = Path::new("/build/source/build");
    let s = store();
    let cmd = format!(": && cd shaders && {CLANG} -E x.h | {METAL} -c - -o x.air && :");
    assert_eq!(host_commands(&s, b, &cmd), [METAL]);
    // Each separator on its own, so dropping one from the split fails.
    for sep in [" ; ", "\n", " | ", " && ", " || "] {
        let cmd = format!("{CLANG} -c a.cc{sep}{METAL} -c k.metal");
        assert_eq!(host_commands(&s, b, &cmd), [METAL], "separator {sep:?}");
    }
}

// The two known errors of a lexical split, pinned so a parser that fixes
// either is noticed and the doc comment updated with it.
#[test]
fn the_lexical_split_errs_in_both_documented_directions() {
    let b = Path::new("/build/source/build");
    let s = store();
    assert_eq!(
        host_commands(&s, b, "sed -e 's|/usr/local|/opt|g' in.txt > out.txt"),
        ["/usr/local", "/opt"]
    );
    assert!(host_commands(&s, b, &format!("sh -c '{METAL} -c k.metal'")).is_empty());
}

// The flag is the gate: a host program without it keeps the sandbox.
#[test]
fn the_sandbox_is_lifted_only_when_allowed_and_needed() {
    let b = Path::new("/build/source/build");
    let s = store();
    let metal = format!("{METAL} -c k.metal");
    assert!(needs_no_chroot(true, &s, b, &metal));
    assert!(!needs_no_chroot(false, &s, b, &metal));
    assert!(!needs_no_chroot(true, &s, b, &format!("{CLANG} -c a.cc")));
}
