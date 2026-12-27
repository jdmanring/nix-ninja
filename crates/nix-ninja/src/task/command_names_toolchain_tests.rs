use super::command_names_toolchain as names;

#[test]
fn a_compiler_by_any_spelling_is_named() {
    assert!(names("gcc -c a.c -o a.o"));
    assert!(names(
        "/nix/store/abc-gcc-wrapper-15.2.0/bin/g++ -o app main.o"
    ));
    assert!(names("cd sub && gfortran -c m.f90"));
    assert!(names("/bin/sh -c \"rm -f x.a && gcc-ar csrDT x.a x.o\""));
    assert!(names("CC=gcc python3 build.py"));
}

#[test]
fn a_generator_is_not() {
    assert!(!names("python3 gen.py --out gen.h"));
    assert!(!names("cmake -E copy_if_different a b"));
    assert!(!names("./gen.sh out.txt"));
    assert!(!names("glib-mkenums --template t.h.in a.h"));
}

/// A word is told by its last bytes. Both questions answer as they do where
/// each word is taken apart at its slashes and its name looked up in the list.
#[test]
fn the_end_of_a_word_answers_for_its_name() {
    use super::{command_names_toolchain, names_only_absolute_toolchain, TOOLCHAIN_TOOLS};
    let words = |cmd: &str| -> Vec<String> {
        cmd.split(|c: char| c.is_whitespace() || ";|&()<>\"'`=".contains(c))
            .filter(|w| TOOLCHAIN_TOOLS.contains(&w.rsplit('/').next().unwrap_or(w)))
            .map(str::to_string)
            .collect()
    };
    let pieces = [
        "gcc",
        "gcc-ranlib",
        "-ranlib",
        "ld",
        ".bfd",
        "a",
        "/",
        "=",
        " ",
        ";",
        "\u{85}",
        "\u{e9}",
        "objcopy-long",
    ];
    let (mut named, mut absolute) = (0, 0);
    let mut commands = vec![String::new()];
    for _ in 0..5 {
        commands = commands
            .iter()
            .flat_map(|c| pieces.map(|p| format!("{c}{p}")))
            .collect();
        for cmd in &commands {
            let want = words(cmd);
            assert_eq!(command_names_toolchain(cmd), !want.is_empty(), "{cmd:?}");
            let all = !want.is_empty() && want.iter().all(|w| w.starts_with('/'));
            assert_eq!(names_only_absolute_toolchain(cmd), all, "{cmd:?}");
            named += usize::from(!want.is_empty());
            absolute += usize::from(all);
        }
    }
    assert!(named > 1000 && absolute > 1000, "{named} {absolute}");
    for tool in TOOLCHAIN_TOOLS {
        assert!(command_names_toolchain(&format!("x /b/{tool} y")), "{tool}");
        assert!(command_names_toolchain(tool), "{tool}");
    }
}
