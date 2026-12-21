use super::rebase_post_cd;
use std::path::{Path, PathBuf};

#[test]
fn a_post_cd_reference_resolves_under_the_cd_target() {
    // No prologue: the reference is already build-root-relative.
    assert_eq!(
        rebase_post_cd(Path::new(""), "src/gen/version.py"),
        PathBuf::from("src/gen/version.py")
    );
    // `cd src/nix &&`: the same spelling names a file one level down.
    assert_eq!(
        rebase_post_cd(Path::new("src/nix"), "gen/version.py"),
        PathBuf::from("src/nix/gen/version.py")
    );
    // A climb pops the cd target instead of surviving into the result,
    // which is what makes the path resolvable from the build root.
    assert_eq!(
        rebase_post_cd(Path::new("src/nix"), "../../scripts/build.py"),
        PathBuf::from("scripts/build.py")
    );
    // Popping past the root accumulates, rather than silently anchoring.
    assert_eq!(
        rebase_post_cd(Path::new("a"), "../../outside/x"),
        PathBuf::from("../outside/x")
    );
}
