use super::{riding_trees, tar_source_trees, undeclared_outputs};
use std::path::{Path, PathBuf};

/// zziplib 0.13.80's `manpages.tar` edge as its task carries it.
const ZZIP: &str = r#"cd /build/source/build/docs && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "test -d man3 && rm -rf man3; mkdir man3" && /nix/store/kp6p38x6zb21n7gdlnp9nsm2aagq7sg2-python3-3.13.17/bin/python3 /build/source/docs/zzipdoctool/dbk2man.py -o man3 man zziplib.xml -vv && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "test -d man3/man3 && mv man3 man3_; test -d man3_/man3 && mv man3_/man3 .; rm -rf man3_" && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "chmod 664 man3/*.3" && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "tar cf manpages.tar man3" && /nix/store/hc49zakwkkyp9zlyl80b71jhxkpn4hsx-bash-5.3p9/bin/bash -c "ls -l \`pwd\`/manpages.tar >&2 || true""#;

fn build() -> &'static Path {
    Path::new("/build/source/build")
}

#[test]
fn a_made_directory_archived_into_a_declared_tar_is_a_tree() {
    let declared = vec![PathBuf::from("docs/manpages.tar")];
    let want = PathBuf::from("docs/man3");
    assert_eq!(
        tar_source_trees(&declared, ZZIP, build()),
        vec![want.clone()]
    );
    assert!(undeclared_outputs(&declared, Some(ZZIP), build()).contains(&want));
    assert!(riding_trees(&declared, ZZIP, build()).contains(&want));
    // Make then archive, with the mkdir plain and single-quoted inside
    // the `-c` string: the mkdir is what names the tree here.
    let cd = "cd /build/source/build/docs && ";
    for mk in ["mkdir", "'mkdir'"] {
        let cmd = format!("{cd}bash -c \"{mk} man3; tar cf manpages.tar man3\"");
        assert_eq!(
            tar_source_trees(&declared, &cmd, build()),
            vec![want.clone()],
            "{cmd}"
        );
    }
}

#[test]
fn anything_short_of_make_then_archive_names_nothing() {
    let declared = vec![PathBuf::from("docs/manpages.tar")];
    let cd = "cd /build/source/build/docs && ";
    for cmd in [
        format!("{cd}bash -c \"mkdir man3\" && bash -c \"tar cf other.tar man3\""),
        format!("{cd}bash -c \"tar cf manpages.tar man3\""),
        format!("{cd}bash -c \"mkdir man3; tar xf manpages.tar man3\""),
        format!("{cd}bash -c \"mkdir man3; tar cf manpages.tar -C sub man3\""),
        format!("{cd}bash -c \"mkdir man3; cd x; tar cf manpages.tar man3\""),
        format!("{cd}bash -c \"mkdir ../up; tar cf manpages.tar ../up\""),
    ] {
        assert!(
            tar_source_trees(&declared, &cmd, build()).is_empty(),
            "{cmd}"
        );
    }
}
