use super::alias_names_take_the_placeholder;
use crate::derived::{DerivedFile, InputLines};
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;

const REAL: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-qemu-11.1.2";
const FAKE: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-qemu-11.1.2";

/// The alias list after the pass, for a step whose command is `cmd`.
fn aliases(cmd: &str, list: &str) -> String {
    aliases_beside(cmd, "a.c", list)
}

/// The same for a step that carries `input`.
fn aliases_beside(cmd: &str, input: &str, list: &str) -> String {
    let store_dir = StoreDir::new(std::path::Path::new("/nix/store")).unwrap();
    let file = SingleDerivedPath::Opaque(store_dir.parse(FAKE).unwrap());
    let file = DerivedFile::new(file, input.into(), None);
    let lines = InputLines::new([&file], &store_dir);
    let mut drv = Derivation::new(
        "step".parse().unwrap(),
        b"x86_64-linux"[..].into(),
        b"/builder"[..].into(),
    );
    drv.args.push(cmd.as_bytes().to_vec().into());
    drv.env.insert(
        b"NIX_NINJA_ALIASES"[..].into(),
        list.as_bytes().to_vec().into(),
    );
    alias_names_take_the_placeholder(&mut drv, &lines, &[(REAL.into(), FAKE.into())]);
    String::from_utf8(drv.env[&b"NIX_NINJA_ALIASES"[..]].to_vec()).unwrap()
}

#[test]
fn a_step_that_never_names_the_output_does_not_key_on_it() {
    let list = format!("Makefile=../Makefile\nqemu-bundle{REAL}/share/a.png=../../a.png");
    assert_eq!(
        aliases("gcc -c a.c -o a.o", &list),
        list.replace(REAL, FAKE)
    );
}

#[test]
fn a_name_that_opens_with_the_store_directory_is_covered() {
    let list = format!("{}/lib/liba.so=liba.so.1", &REAL[1..]);
    assert_eq!(
        aliases("gcc -c a.c", &list),
        list.replace(&REAL[1..], &FAKE[1..])
    );
}

#[test]
fn a_step_that_names_the_output_keeps_the_spelling_it_uses() {
    let list = format!("{}/lib/liba.so=liba.so.1", &REAL[1..]);
    let cmd = format!("ln -s liba.so.1 {}/lib/liba.so", &REAL[1..]);
    assert_eq!(aliases(&cmd, &list), list);
}

#[test]
fn a_step_given_a_file_under_the_outputs_name_keeps_the_spelling() {
    let list = format!("{}/lib/liba.so=liba.so.1", &REAL[1..]);
    let input = format!("{}/lib/liba.so.1", &REAL[1..]);
    assert_eq!(aliases_beside("gcc -o b", &input, &list), list);
}
