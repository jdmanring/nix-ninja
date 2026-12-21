use super::{python_module_candidates, python_module_invocation};

fn split(s: &str) -> Vec<String> {
    shell_words::split(s).unwrap()
}

#[test]
fn a_dash_m_module_is_read_with_its_search_roots() {
    let got = python_module_invocation(&split("env PYTHONPATH=../src python3 -m gen.emit gen.h"));
    assert_eq!(
        got,
        Some(("gen.emit".into(), vec!["../src".into(), ".".into()]))
    );
    let got = python_module_invocation(&split(
        "PYTHONPATH=a:b /nix/store/x/bin/python3.13 -B -m pkg.mod",
    ));
    assert_eq!(
        got,
        Some(("pkg.mod".into(), vec!["a".into(), "b".into(), ".".into()]))
    );
    assert_eq!(
        python_module_invocation(&split("python3 -m gen.emit")),
        Some(("gen.emit".into(), vec![".".into()]))
    );
    // Not a module invocation: a script, a flag after -m, no python.
    assert_eq!(
        python_module_invocation(&split("python3 gen/emit.py -m x")),
        None
    );
    assert_eq!(python_module_invocation(&split("python3 -m -x")), None);
    assert_eq!(python_module_invocation(&split("perl -m gen.emit")), None);
}

#[test]
fn candidates_cover_module_and_package_under_every_root() {
    let roots = vec!["../src".to_string(), ".".to_string()];
    assert_eq!(
        python_module_candidates("gen.emit", &roots),
        vec![
            "../src/gen/emit.py",
            "../src/gen/emit/__init__.py",
            "gen/emit.py",
            "gen/emit/__init__.py"
        ]
    );
}
