use super::{pass_env_inputs, store_path_regex};
use harmonia_store_path::StoreDir;
use std::path::Path;

const A: &str = "/nix/store/hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-a";
const B: &str = "/nix/store/yd7b19apvrgy9al2zshyyy50ag983f1a-b";

fn run(value: &str, host: bool) -> anyhow::Result<Vec<String>> {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let re = store_path_regex(&store);
    Ok(pass_env_inputs(&store, &re, "V", value, host)?
        .iter()
        .map(|sp| store.display(sp).to_string())
        .collect())
}

#[test]
fn every_store_path_a_value_names_is_an_input() {
    assert_eq!(run(A, false).unwrap(), vec![A]);
    assert_eq!(run(&format!("{A}/bin/prelude.sh"), false).unwrap(), vec![A]);
    assert_eq!(
        run(&format!("{A}/lib/python:{B}/lib/python"), false).unwrap(),
        vec![A, B]
    );
    assert!(
        run("8", false).unwrap().is_empty(),
        "a plain value adds nothing"
    );
}

#[test]
fn a_host_path_is_refused_unless_the_build_asked_for_host_access() {
    assert!(run("/usr/lib/libfoo.so", false).is_err());
    assert!(run("/usr/lib/libfoo.so", true).unwrap().is_empty());
}

#[test]
fn a_value_spelling_the_store_with_no_valid_path_is_refused() {
    // A truncated hash, and the store directory itself.
    assert!(run("/nix/store/hjbdq8s5-a", false).is_err());
    assert!(run("/nix/store", true).is_err());
}
