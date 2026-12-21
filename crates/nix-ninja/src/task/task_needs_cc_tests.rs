use super::{cc_lookup_is_implied, names_only_absolute_toolchain, task_needs_cc};

/// abduco-static's refused configure compile: the cross wrapper named by
/// store path under its target prefix asks PATH for no `cc`, nor does the
/// same name as the bare program; inside `sh -c` it does, and a prefixed
/// name that is no toolchain program leaves the object-output arm as it was.
#[test]
fn a_prefixed_compiler_named_by_absolute_path_implies_no_lookup() {
    const MUSL: &str = "/nix/store/af8mbc269n56fvikr8d2ixzz0qlld55c-x86_64-unknown-linux-musl-gcc-wrapper-16.2.0/bin/x86_64-unknown-linux-musl-gcc -c -o ./conf102-1-1.o ./conf102-1-1.c";
    assert!(!cc_lookup_is_implied(MUSL, ["./conf102-1-1.o"].into_iter()));
    // Bare as the command's program: emission resolves and carries it.
    assert!(!cc_lookup_is_implied(
        "x86_64-unknown-linux-musl-gcc -c -o ./c.o ./c.c",
        ["./c.o"].into_iter()
    ));
    // Behind a `cd` prologue the program is still the compiler, and it
    // is the command's program, not its first word, that counts.
    assert!(!cc_lookup_is_implied(
        "cd /b/python && x86_64-unknown-linux-musl-gcc -c -o ./c.o ./c.c",
        ["./c.o"].into_iter()
    ));
    // Bare inside `sh -c`: looked up in the sandbox, so still a lookup.
    assert!(cc_lookup_is_implied(
        "sh -c 'x86_64-unknown-linux-musl-gcc -c -o ./c.o ./c.c'",
        ["./c.o"].into_iter()
    ));
    assert!(cc_lookup_is_implied(
        "/x/bin/x86_64-unknown-linux-musl-pkg-config --cflags z > f.o",
        ["f.o"].into_iter()
    ));
    assert!(cc_lookup_is_implied(
        "/x/bin/llvm-as -o f.o f.ll",
        ["f.o"].into_iter()
    ));
    // A prefixed toolchain path as an OPERAND is data, not the program.
    assert!(cc_lookup_is_implied(
        "/x/bin/gen-tool --out probes.o -s probes.d /nix/store/q-aarch64-unknown-linux-gnu-ld",
        ["probes.o"].into_iter()
    ));
}

/// glib's probe object: a tracing tool that execs the compiler from
/// inside its own process, so no toolchain name is on the line.
const DTRACE: &str = "/nix/store/x-systemtap/bin/dtrace -G -s ../gobject/gobject_probes.d \
         -o gobject/libgobject-2.0.so.0.8800.3.p/gobject_probes.o";

#[test]
fn a_generator_writing_an_object_gets_the_compiler() {
    assert!(task_needs_cc(
        None,
        DTRACE,
        ["gobject/libgobject-2.0.so.0.8800.3.p/gobject_probes.o"].into_iter()
    ));
}

/// THE NEGATIVE CONTROL, and it is the whole reason the arm is gated:
/// the same command writing a non-object output keeps the small closure.
#[test]
fn the_same_generator_writing_a_stamp_does_not() {
    assert!(!task_needs_cc(
        None,
        DTRACE,
        ["gobject/probes.stamp"].into_iter()
    ));
}

/// mesa-libclc: OpenCL `.cl` to LLVM bitcode, with clang named by ABSOLUTE
/// store path out of `LIBCLC_CUSTOM_LLVM_TOOLS_BINARY_DIR`. The task needs
/// the compiler CLOSURE (the name test is deliberately broad) but must NOT
/// be refused for a `cc` it never invokes.
const LIBCLC: &str = "/nix/store/6mdfy351-bin/clang -c -o lib/subnormal_config.cl.bc \
         lib/spirv/subnormal_config.cl";

#[test]
fn an_absolute_toolchain_path_does_not_demand_a_path_resolved_cc() {
    // Still carries the name, so the closure choice is unchanged...
    assert!(task_needs_cc(
        None,
        LIBCLC,
        ["lib/subnormal_config.cl.bc"].into_iter()
    ));
    // ...but nothing on the line needs resolving through PATH.
    assert!(names_only_absolute_toolchain(LIBCLC));
}

/// The other half, so the arm above cannot be satisfied by weakening the
/// name test: a BARE `clang` comes from PATH and must still be refused
/// when the compiler is absent, which is the loud failure the driver
/// wants rather than a task that fails later with `not found`.
#[test]
fn a_bare_toolchain_name_is_not_only_absolute() {
    assert!(!names_only_absolute_toolchain(
        "clang -c -o lib/x.bc lib/x.cl"
    ));
    // Mixed: one absolute, one bare. The bare one needs PATH.
    assert!(!names_only_absolute_toolchain(
        "/nix/store/x/bin/clang && gcc -c y.c"
    ));
    // No toolchain name at all is not "only absolute".
    assert!(!names_only_absolute_toolchain("python3 gen.py"));
}

/// The two arms that predate the output-shape one, EACH ISOLATED FROM IT.
/// A first version of this test used `gcc -c a.c -o a.o`, whose output is
/// object shaped, so the output-shape arm answered first and a mutant
/// deleting the command-line arm survived. A LINK is the shape that
/// separates them: it names the compiler and writes no object.
#[test]
fn a_named_compiler_and_a_gcc_dependency_each_suffice() {
    assert!(task_needs_cc(
        None,
        "gcc -o prog a.o b.o",
        ["prog"].into_iter()
    ));
    assert!(task_needs_cc(
        Some("gcc"),
        "cmake -E touch x",
        ["x"].into_iter()
    ));
    assert!(!task_needs_cc(None, "cmake -E touch x", ["x"].into_iter()));
}

/// THE COMBINATION THE REFUSAL GATE ACTUALLY COMPUTES, which is what no arm
/// covered and why a wrong repair could have shipped. The tests above assert
/// `task_needs_cc` and `names_only_absolute_toolchain` separately; the gate
/// is neither, and its two halves disagree about the case that costs a
/// package: a command naming NO toolchain.
///
/// Three shapes, and the polarity that must hold for each:
///
///   llvm-min-tblgen  - absolute path, `.inc` output, no toolchain named.
///     `needs_cc` is true because the EDGE is `deps = gcc`, and nothing asks
///     PATH for a compiler, so it must NOT be refused. This is the rustc
///     1.98.1 shape: 41 edges, the package aborted, the KDE stack behind it.
///   dtrace           - no toolchain named, OBJECT output. A generator execs
///     the compiler from inside its own process, so it DOES need `cc` on
///     PATH and must be refused when the compiler is absent.
///   bare `gcc`       - names a toolchain without a leading slash, so it
///     comes from PATH and must be refused.
#[test]
fn the_refusal_gate_answers_by_why_the_compiler_is_needed() {
    // VERBATIM from the live round's `refused command:` line, truncated at
    // the 400-character cap the driver itself prints at. A paraphrase would
    // let the fixture drift from the command that actually failed.
    let tblgen = "cd /build/rustc-1.98.1-src/build/x86_64-unknown-linux-gnu/llvm/build/include/llvm/IR \
             && /build/rustc-1.98.1-src/build/x86_64-unknown-linux-gnu/llvm/build/bin/llvm-min-tblgen \
             -gen-intrinsic-impl \
             -I/build/rustc-1.98.1-src/src/llvm-project/llvm/include/llvm/IR \
             -I/build/rustc-1.98.1-src/build/x86_64-unknown-linux-gnu/llvm/build/include \
             -I/build/rustc-1.98.1-src/src/llvm-project/llvm/include -no-warn-o";
    assert!(
        !cc_lookup_is_implied(tblgen, ["include/llvm/IR/IntrinsicImpl.inc"].into_iter()),
        "an absolute generator writing a .inc asks PATH for no compiler"
    );
    assert!(
        !cc_lookup_is_implied(tblgen, ["include/llvm/IR/IntrinsicImpl.h"].into_iter()),
        "and neither does the header spelling"
    );

    // THE ARM A WRONG REPAIR BREAKS, and it is the whole reason this
    // predicate exists: the same "names no toolchain" reading that must NOT
    // refuse the tblgen edge MUST refuse this one.
    assert!(
        cc_lookup_is_implied(DTRACE, ["gobject_probes.o"].into_iter()),
        "a generator writing an OBJECT execs the compiler and needs it on PATH"
    );
    // The negative control on the same command: the object SHAPE is what
    // decides, exactly as it does in `task_needs_cc`.
    assert!(
        !cc_lookup_is_implied(DTRACE, ["probes.stamp"].into_iter()),
        "a generator writing a stamp keeps the small closure"
    );

    assert!(
        cc_lookup_is_implied("clang -c -o lib/x.bc lib/x.cl", ["lib/x.bc"].into_iter()),
        "a bare toolchain name comes from PATH and must be refused"
    );
    assert!(
        !cc_lookup_is_implied(
            "/nix/store/x/bin/clang -c -o lib/x.bc lib/x.cl",
            ["lib/x.bc"].into_iter()
        ),
        "an absolute toolchain path exec's itself and needs no lookup"
    );
    // appstream-qt 1.1.3's resource edge: `as` is the C name, not the
    // assembler; the same word as a program still asks for the lookup.
    assert!(
        !cc_lookup_is_implied(
            "/nix/store/x/bin/glib-compile-resources ../src/appstream.gresource.xml \
                 --sourcedir ../data --c-name as --internal --generate --target src/as-resources.c",
            ["src/as-resources.c"].into_iter()
        ),
        "a long option's value names no program"
    );
    assert!(
        cc_lookup_is_implied("as -o x.o x.s", ["x.o"].into_iter()),
        "the assembler by bare name still needs PATH"
    );
}

/// THE THIRD SHAPE OF "EXECS THE COMPILER UNNAMED": a generator writing
/// something that is NOT object shaped, which the `dtrace` arm cannot see.
///
/// `g-ir-scanner` reaches `distutils`' `UnixCCompiler` through
/// `giscanner/ccompiler.py` and shells bare `gcc` to preprocess, then
/// writes a `.gir`. Measured 2026-10-16 on libayatana-appindicator
/// 0.5.92, task `cnayivpcpxk9j6dgd7abvjndj7cvh5gf`: the scanner resolved
/// its sources and ran, then died `FileNotFoundError: [Errno 2] 'gcc'`
/// through `spawn.py` and `subprocess._execute_child`, with ten PATH
/// entries and no `cc` among them.
///
/// THE COMMAND IS VERBATIM from that task's own derivation, so the
/// fixture cannot drift from what failed. Note the two properties that
/// made every earlier arm silent: the program is named by ABSOLUTE store
/// path, and the output is a `.gir`.
/// THE SCANNER BEHIND MESON'S EXE WRAPPER. gobject-introspection 1.86.0
/// builds its own girs with the in-tree scanner, and meson wraps the
/// command to set its environment, so the program is `meson` and the
/// scanner survives only in the pickle's name. Measured on B 2026-12-01:
/// task `1mv901l3` (gir/GLib-2.0.gir) died `command 'gcc' failed: No such
/// file or directory` with no compiler on its PATH. ARGV VERBATIM from
/// that task's derivation.
#[test]
fn a_meson_wrapped_scanner_needs_the_compiler() {
    let wrapped = "/nix/store/3xagjayn5grnk743ijysnmrm6rlva4wc-meson-1.10.2/bin/meson --internal exe \
             --unpickle /build/gobject-introspection-1.86.0/build/meson-private/meson_exe_g-ir-scanner_a934cc248ce7bfbed6bc36898f09fdd1ad8bbbb3.dat";
    assert!(task_needs_cc(
        None,
        wrapped,
        ["gir/GLib-2.0.gir"].into_iter()
    ));
    assert!(cc_lookup_is_implied(
        wrapped,
        ["gir/GLib-2.0.gir"].into_iter()
    ));
    assert!(super::generator_execs_cc_unnamed(
        "meson --internal exe --capture x.gir -- /build/b/tools/g-ir-scanner --output x.gir"
    ));
    // NEGATIVE CONTROLS: another wrapped program, a pickle name that is
    // not meson's shape, and meson itself unwrapped carry nothing.
    let other = wrapped.replace("g-ir-scanner", "glib-mkenums");
    assert!(!task_needs_cc(None, &other, ["x.h"].into_iter()));
    assert!(!super::generator_execs_cc_unnamed(
        "meson --internal exe --unpickle /b/meson_exe_g-ir-scanner_notadigest.dat"
    ));
    assert!(!super::generator_execs_cc_unnamed(
        "meson --internal regenerate g-ir-scanner"
    ));
    assert!(!super::generator_execs_cc_unnamed(
        "meson --internal exe --capture g-ir-scanner -- cat x"
    ));
}

#[test]
fn a_scanner_writing_a_gir_execs_the_compiler_and_needs_it() {
    let gir = "cd /build/source/src && /nix/store/grr3rr630dr0ksl2d92dzcwc7p77vb4b-gobject-introspection-1.86.0-dev/bin/g-ir-scanner \
             app-indicator.c app-indicator.h \
             --add-include-path=/build/source/build/src \
             --c-include=libayatana-appindicator/app-indicator.h \
             --symbol-prefix=app --identifier-prefix=App \
             --namespace=AyatanaAppIndicator3 --nsversion=0.1 --quiet --warn-all \
             --include=GObject-2.0 --include=Gtk-3.0 \
             --library-path=/build/source/build/src --library=ayatana-appindicator3 \
             --output /build/source/build/src/AyatanaAppIndicator3-0.1.gir";
    assert!(
        cc_lookup_is_implied(gir, ["src/AyatanaAppIndicator3-0.1.gir"].into_iter()),
        "a scanner writing a .gir shells bare gcc and needs it on PATH"
    );

    // THE NEGATIVE CONTROL, and it is the arm that keeps this from being
    // "any command mentioning the scanner": a scanner that is NOT the
    // program - here a shell wrapper that merely names it as an argument -
    // must not carry the compiler closure.
    assert!(
        !cc_lookup_is_implied(
            "/nix/store/x/bin/bash -c 'echo g-ir-scanner > /build/x.gir'",
            ["x.gir"].into_iter()
        ),
        "naming the scanner as an argument is not running it"
    );

    // And the tblgen shape above must STILL not be refused, so this arm
    // cannot be satisfied by making the predicate broadly true.
    assert!(
        !cc_lookup_is_implied(
            "/build/bin/llvm-min-tblgen -gen-intrinsic-impl -o x.inc",
            ["x.inc"].into_iter()
        ),
        "an absolute generator writing a .inc still asks PATH for nothing"
    );
}
