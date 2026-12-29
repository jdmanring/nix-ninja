use super::command_program;

#[test]
fn every_shape_the_pick_steps_over() {
    assert_eq!(command_program(": && gcc -c a.c && :"), Some("gcc"));
    assert_eq!(command_program("cd sub && python3 gen.py"), Some("python3"));
    assert_eq!(command_program("cd && ls"), Some("ls"));
    assert_eq!(command_program("cd \"/b/a dir/x\" && ls"), Some("ls"));
    assert_eq!(command_program("cd \"/b/dir\" && ls"), Some("ls"));
    assert_eq!(
        command_program("\"/nix/store/x/bin/python3.14\" gen.py"),
        Some("/nix/store/x/bin/python3.14")
    );
    assert_eq!(
        command_program("PYTHONPATH=../src python3 -m rules.generator"),
        Some("python3")
    );
    assert_eq!(command_program("A=1 B=two prog"), Some("prog"));
    assert_eq!(
        command_program("env PYTHONPATH=../src python3 -m gen.emit gen.h"),
        Some("python3")
    );
    assert_eq!(command_program("env python3 x.py"), Some("python3"));
    let of_a_command = "A=$(sed 1q \"$(cat x)\") B=1; prog $A";
    assert_eq!(command_program(of_a_command), Some("prog"));
    assert_eq!(command_program("env"), None);
    // meson's absolute `env` (qemu 11.1.2's docs edge), and a program
    // whose name only ends in env.
    assert_eq!(
        command_program("/nix/store/x-coreutils-9.12/bin/env A=1 /b/pyvenv/bin/sphinx-build -q"),
        Some("/b/pyvenv/bin/sphinx-build")
    );
    assert_eq!(
        command_program("/usr/bin/env python3 x.py"),
        Some("python3")
    );
    assert_eq!(command_program("/x/bin/myenv a"), Some("/x/bin/myenv"));
    let words = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    assert_eq!(
        super::link_tool_word(&words(
            "/nix/store/x-coreutils-9.12/bin/env A=1 ld -o x a.o"
        )),
        Some("ld")
    );
    // pipewire 1.6.12's doc edge, cut to two entries per quoted value:
    // each quoted assignment is one word whatever it holds.
    let pw = r#"env BUILD_DIR=/build/source/build/doc 'LIBPIPEWIRE_MODULES=<ul><li>\ref page_module_access "libpipewire-module-access(7)"</li></ul>' 'PIPEWIRE_PULSE_MODULES=<ul><li>\ref page_pulse_module_alsa_sink "x(7)"</li></ul>' /build/source/doc/input-filter-md.py --index ../doc/tree.dox"#;
    assert_eq!(
        command_program(pw),
        Some("/build/source/doc/input-filter-md.py")
    );
    assert_eq!(
        command_program(r#"env "A=x y\" z" 'B=1' prog"#),
        Some("prog")
    );
    assert_eq!(command_program("env 'A=never closed"), None);
    // Not assignments: a flag with a value, a path, a name a shell rejects.
    assert_eq!(command_program("-DX=1 prog"), Some("-DX=1"));
    assert_eq!(command_program("./a=b"), Some("./a=b"));
    assert_eq!(command_program("1A=x prog"), Some("1A=x"));
    assert_eq!(command_program("=x prog"), Some("=x"));
    assert_eq!(command_program("   "), None);
    assert_eq!(command_program("cd sub"), None);
    // gyp's mtime_preserving_solink, the shape of every gyp project's
    // shared-library link. Read from the generator rather than from a
    // build: gyp/pylib/gyp/generator/ninja.py.
    assert_eq!(
        command_program(
            "if [ ! -e $lib -o ! -e $lib.TOC ]; then /nix/store/x/bin/cc -shared \
                 -o lib/libpkcs11testmodule.so; else :; fi"
        ),
        Some("/nix/store/x/bin/cc")
    );
}
