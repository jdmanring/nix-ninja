use super::{
    declared_source_alias, relative_from, xkb_map_variants_reads, xkb_options_symbols_reads,
    xkb_rules_generator_reads, Scratch,
};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::path::PathBuf;

fn fixture(tag: &str, with_generator: bool) -> Scratch {
    let d = Scratch::new(format!("nn-xkb-reads-{tag}-{}", std::process::id()));
    for sub in [
        "build",
        "rules/generator",
        "rules/compat",
        "symbols/macintosh_vndr",
        "keycodes",
    ] {
        fs::create_dir_all(d.join(sub)).unwrap();
    }
    if with_generator {
        fs::write(d.join("rules/generator/__init__.py"), "").unwrap();
    }
    fs::write(
        d.join("symbols/capslock"),
        "xkb_symbols \"backspace\" {};\n",
    )
    .unwrap();
    symlink("capslock", d.join("symbols/caps")).unwrap();
    fs::write(
        d.join("symbols/macintosh_vndr/apple"),
        "xkb_symbols \"x\" {};\n",
    )
    .unwrap();
    fs::write(d.join("keycodes/evdev"), "xkb_keycodes \"evdev\" {};\n").unwrap();
    fs::write(d.join("rules/base.xml"), "<xkbConfigRegistry/>\n").unwrap();
    fs::write(d.join("rules/compat/variantsMapping-vendors.lst"), "\n").unwrap();
    // 2.49's list names, and a file in the same directory that is not a list.
    fs::write(d.join("rules/compat/migrations.lst"), "\n").unwrap();
    fs::write(d.join("rules/compat/vendors.lst"), "\n").unwrap();
    fs::write(d.join("rules/compat/notes.txt"), "not read\n").unwrap();
    fs::write(d.join("README"), "not read\n").unwrap();
    d
}

#[test]
fn the_read_set_holds_sections_vendor_dirs_aliases_and_registries_only() {
    let d = fixture("set", true);
    let got: Vec<PathBuf> = xkb_rules_generator_reads(&d.join(""))
        .into_iter()
        .map(|p| p.strip_prefix(d.join("")).unwrap().to_path_buf())
        .collect();
    for want in [
        "keycodes/evdev",
        "symbols/caps",
        "symbols/capslock",
        "symbols/macintosh_vndr/apple",
        "rules/base.xml",
        "rules/compat/variantsMapping-vendors.lst",
        "rules/compat/migrations.lst",
        "rules/compat/vendors.lst",
    ] {
        assert!(
            got.contains(&PathBuf::from(want)),
            "{want} missing from {got:?}"
        );
    }
    assert!(!got.contains(&PathBuf::from("README")), "{got:?}");
    assert!(
        !got.contains(&PathBuf::from("rules/compat/notes.txt")),
        "{got:?}"
    );
    assert!(
        !got.iter().any(|p| p.starts_with("rules/generator")),
        "{got:?}"
    );
}

#[test]
fn the_alias_rides_as_link_text_and_the_file_it_names_as_content() {
    let d = fixture("alias", true);
    let build = d.join("build");
    let (links, target) = declared_source_alias(&build, "../symbols/caps", true, false)
        .expect("an in-tree alias in the read set is carried as an alias");
    assert_eq!(
        links,
        vec![("../symbols/caps".to_string(), "capslock".to_string())]
    );
    assert_eq!(target, PathBuf::from("../symbols/capslock"));
}

#[test]
fn a_root_without_the_generator_package_reads_nothing() {
    let d = fixture("other", false);
    assert!(xkb_rules_generator_reads(&d.join("")).is_empty());
}

/// The argv of the failing 2.47 edge (task derivation `073nz40z`), with
/// the source root moved to the fixture.
fn map_variants_args(script: &str) -> Vec<String> {
    shell_words::split(&format!(
        "{script} --has-variant --number=1 --vendor rules/0141-ml1v1_s.part \
             ../rules/compat/variantsMapping-vendors.lst"
    ))
    .unwrap()
}

/// The names the call site uploads: each read relative to the build dir.
fn names(build: &Path, got: Vec<PathBuf>) -> Vec<PathBuf> {
    got.iter()
        .map(|p| relative_from(p, build).unwrap())
        .collect()
}

#[test]
fn the_map_variants_program_reads_its_roots_symbols_tree_only() {
    let d = fixture("mv", false);
    fs::write(d.join("rules/compat/map-variants.py"), "").unwrap();
    let build = d.join("build");
    for script in [
        d.join("rules/compat/map-variants.py").display().to_string(),
        "../rules/compat/map-variants.py".to_string(),
    ] {
        let got = names(
            &build,
            xkb_map_variants_reads(&build, Path::new(""), &map_variants_args(&script)),
        );
        assert_eq!(
            got,
            [
                "../symbols/caps",
                "../symbols/capslock",
                "../symbols/macintosh_vndr/apple"
            ]
            .map(PathBuf::from)
            .to_vec(),
            "{script}"
        );
    }
}

#[test]
fn another_command_or_a_root_without_symbols_reads_nothing() {
    let d = fixture("mv-no", false);
    fs::write(d.join("rules/compat/map-variants.py"), "").unwrap();
    // Two levels below the root, so its root would read symbols/.
    fs::create_dir_all(d.join("tools/x")).unwrap();
    fs::write(d.join("tools/x/map-variants.py"), "").unwrap();
    let build = d.join("build");
    let none = |script: &str| {
        xkb_map_variants_reads(&build, Path::new(""), &map_variants_args(script)).is_empty()
    };
    assert!(
        none("../tools/x/map-variants.py"),
        "a same-named script elsewhere"
    );
    assert!(none("../rules/compat/map-variant.py"), "another name");
    assert!(
        none("../rules/compat/absent/map-variants.py"),
        "no such script"
    );
    fs::remove_dir_all(d.join("symbols")).unwrap();
    assert!(
        none("../rules/compat/map-variants.py"),
        "a root without symbols/"
    );
}

/// The argv of the failing 2.47 edge (leaf `kg891f1w`), with the source
/// root moved to ROOT.
fn options_args(script: &str, root_flag: &[&str]) -> Vec<String> {
    let mut a: Vec<String> = [
        "meson",
        "--internal",
        "exe",
        "--capture",
        "rules/0440-option_types.part",
        "--",
        script,
        "--rules-section=types",
    ]
    .map(String::from)
    .to_vec();
    a.extend(root_flag.iter().map(|s| s.to_string()));
    a.extend(["../rules/base.xml", "../rules/base.extras.xml"].map(String::from));
    a
}

fn options_fixture(tag: &str) -> Scratch {
    let d = fixture(tag, false);
    fs::create_dir_all(d.join("types")).unwrap();
    fs::write(d.join("types/basic"), "xkb_types \"basic\" {};\n").unwrap();
    fs::write(d.join("rules/generate-options-symbols.py"), "").unwrap();
    fs::write(d.join("rules/0000-hdr.part"), "\n").unwrap();
    fs::write(d.join("rules/0070-options_keycodes.part"), "\n").unwrap();
    d
}

#[test]
fn the_options_script_reads_the_sections_and_parts_of_its_config_root() {
    let d = options_fixture("opt");
    let build = d.join("build");
    let root = d.join("").display().to_string();
    let root = root.trim_end_matches('/');
    let script = format!("{root}/rules/generate-options-symbols.py");
    let want: Vec<PathBuf> = [
        "../keycodes/evdev",
        "../rules/0000-hdr.part",
        "../rules/0070-options_keycodes.part",
        "../symbols/caps",
        "../symbols/capslock",
        "../symbols/macintosh_vndr/apple",
        "../types/basic",
    ]
    .map(PathBuf::from)
    .to_vec();
    let eq_flag = format!("--xkb-config-root={root}");
    for flag in [
        vec!["--xkb-config-root", root],
        vec![eq_flag.as_str()],
        vec!["--xkb-config-root", ".."],
    ] {
        let got = names(
            &build,
            xkb_options_symbols_reads(&build, Path::new(""), &options_args(&script, &flag)),
        );
        assert_eq!(got, want, "{flag:?}");
    }
}

#[test]
fn another_script_or_a_root_without_data_reads_nothing() {
    let d = options_fixture("opt-no");
    let build = d.join("build");
    let none = |script: &str, flag: &[&str]| {
        xkb_options_symbols_reads(&build, Path::new(""), &options_args(script, flag)).is_empty()
    };
    let root = ["--xkb-config-root", ".."];
    assert!(
        none("../tools/generate-options-symbols.py", &root),
        "a same-named script outside rules/"
    );
    assert!(none("../rules/merge.py", &root), "another rules script");
    // No flag: the root is the directory the command runs in.
    assert!(
        none("../rules/generate-options-symbols.py", &[]),
        "the build dir holds no data"
    );
}
