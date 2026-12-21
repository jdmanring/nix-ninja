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
