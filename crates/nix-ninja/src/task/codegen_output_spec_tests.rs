use super::{codegen_undeclared_writes, codegen_unwritten_outputs};
use std::path::PathBuf;

fn tree(tag: &str, writes: &[&str]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("nn-codegen-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("build-aux/cg")).unwrap();
    std::fs::create_dir_all(root.join("build/src/gen")).unwrap();
    let mut body = String::from("#!/nix/store/x-python3/bin/python3\n");
    for (i, e) in writes.iter().enumerate() {
        body.push_str(&format!("f{i} = open(opts.output + \"{e}\", 'w')\n"));
    }
    std::fs::write(root.join("build-aux/cg/cg"), body).unwrap();
    root
}

fn decl(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

/// libqmi 1.36's shape: the script opens `.md`, meson declares
/// `.sections`. The control is libmbim's shape, where the script opens
/// what the rule declares: nothing to stamp, nothing to add.
#[test]
fn a_codegen_declaring_a_name_it_never_opens_is_stamped_and_its_write_added() {
    let qmi = tree("qmi", &[".c", ".h", ".md"]);
    let cmd = format!(
        "{}/build-aux/cg/cg --input x.json --output src/gen/qmi-pbm",
        qmi.display()
    );
    let build = qmi.join("build");
    let declared = decl(&[
        "src/gen/qmi-pbm.c",
        "src/gen/qmi-pbm.h",
        "src/gen/qmi-pbm.sections",
    ]);
    assert_eq!(
        codegen_unwritten_outputs(&cmd, &build, &declared),
        decl(&["src/gen/qmi-pbm.sections"])
    );
    assert_eq!(
        codegen_undeclared_writes(&cmd, &build, &declared),
        decl(&["src/gen/qmi-pbm.md"])
    );
    // Behind a `cd` into a build subdir, `--output` absolute.
    let cd = format!(
        "cd {b}/src/gen && {r}/build-aux/cg/cg --input x.json --output {b}/src/gen/qmi-pbm",
        b = build.display(),
        r = qmi.display()
    );
    assert_eq!(
        codegen_unwritten_outputs(&cd, &build, &declared),
        decl(&["src/gen/qmi-pbm.sections"])
    );

    let mbim = tree("mbim", &[".c", ".h", ".sections"]);
    let cmd = format!(
        "{}/build-aux/cg/cg --input x.json --output src/gen/mbim-basic",
        mbim.display()
    );
    let declared = decl(&[
        "src/gen/mbim-basic.c",
        "src/gen/mbim-basic.h",
        "src/gen/mbim-basic.sections",
    ]);
    assert!(codegen_unwritten_outputs(&cmd, &mbim.join("build"), &declared).is_empty());
    assert!(codegen_undeclared_writes(&cmd, &mbim.join("build"), &declared).is_empty());

    // A program that is not a python script yields nothing.
    std::fs::write(qmi.join("build-aux/cg/cg"), "\x7fELF opts.output + \".md\"").unwrap();
    let cmd = format!("{}/build-aux/cg/cg --output src/gen/qmi-pbm", qmi.display());
    assert!(
        codegen_unwritten_outputs(&cmd, &build, &decl(&["src/gen/qmi-pbm.sections"])).is_empty()
    );
    let _ = std::fs::remove_dir_all(&qmi);
    let _ = std::fs::remove_dir_all(&mbim);
}
