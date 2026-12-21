use super::rewrite_ancestor_paths;
use std::path::Path;

// The gen_icui18n_shim shape: build dir 5 deep under the work root,
// an argument pointing at the work root's src tree.
#[test]
fn deep_ancestor_becomes_up_chain() {
    let bd = Path::new("/work/qtwe/build/src/core/Release/x86_64");
    let cmd = "python3 gen.py --headers-root /work/qtwe/src/3p/icu/unicode --out gen";
    assert_eq!(
        rewrite_ancestor_paths(cmd, bd),
        "python3 gen.py --headers-root ../../../../../src/3p/icu/unicode --out gen"
    );
}

#[test]
fn build_dir_itself_strips_to_relative() {
    let bd = Path::new("/work/qtwe/build/out");
    assert_eq!(
        rewrite_ancestor_paths("cp /work/qtwe/build/out/a.h b.h", bd),
        "cp a.h b.h"
    );
}

#[test]
fn store_and_system_paths_untouched() {
    let bd = Path::new("/work/qtwe/build/out");
    let cmd = "/nix/store/abc-python/bin/python3 /bin/sh /home/x";
    assert_eq!(rewrite_ancestor_paths(cmd, bd), cmd);
}
