use super::command_is_compile;

/// mesa 26.3.2's `bindings.rs` edge (B, task `qr8w7xii`), program and
/// leading arguments verbatim: a bindgen run defers on the producer
/// index as a compile does. Controls: a
/// generator that names bindgen as an argument, and an ordinary
/// generator, defer only when they are compiles.
#[test]
fn a_bindgen_run_defers_on_the_producer_index() {
    let real = "/nix/store/89ny6j5h67d80w3wqvkggjm1narz0lav-rust-bindgen-0.72.1/bin/bindgen ../src/compiler/rust/bindings.h --output /build/source/build/src/compiler/rust/bindings.rs -- -Isrc -I../src";
    assert!(super::defers_on_misses(false, Some(real)));
    assert!(!super::defers_on_misses(
        false,
        Some("python3 run.py bindgen")
    ));
    assert!(!super::defers_on_misses(
        false,
        Some("python3 gen.py -o x.h")
    ));
    assert!(!super::defers_on_misses(false, None));
    assert!(super::defers_on_misses(true, Some("python3 gen.py -o x.h")));
}

/// mesa 26.3.2's `nvkcl.spv` edge (B, task `0d7gm97q`), program and
/// leading arguments verbatim: a mesa_clc run defers as bindgen does.
/// Control: a command naming mesa_clc as an argument.
#[test]
fn a_mesa_clc_run_defers_on_the_producer_index() {
    let real = "/build/source/build/src/compiler/clc/mesa_clc -o src/nouveau/vulkan/nvkcl.spv --depfile src/nouveau/vulkan/nvkcl.spv.d ../src/nouveau/vulkan/cl/nvk_query.cl ../src/nouveau/vulkan/cl/nvk_copy_indirect.cl -- -I/build/source/src -I/build/source/build/src/nouveau/headers -cl-std=cl2.0";
    assert!(super::defers_on_misses(false, Some(real)));
    assert!(!super::defers_on_misses(
        false,
        Some("python3 run.py src/compiler/clc/mesa_clc")
    ));
}

/// krb5's own shape: an object named like a shared library.
#[test]
fn a_dash_c_compile_naming_a_so_output_is_a_compile() {
    assert!(command_is_compile(Some(
        "gcc -c threads.c -o threads.so -I../../include"
    )));
}

#[test]
fn a_shared_link_is_not_a_compile() {
    assert!(!command_is_compile(Some(
        "gcc -shared -o libfoo.so.1.2.3 a.o b.o"
    )));
}

/// THE ONE THAT PROTECTS THE OTHER FIX. A shell's own `-c` introduces the
/// command rather than describing it, so counting it calls every
/// shell-wrapped link a compile and sends links back down the
/// dynamic-task path where a target handle cannot resolve.
#[test]
fn a_shell_dash_c_is_not_the_compilers() {
    assert!(!command_is_compile(Some(
        "/bin/sh -c gcc\\ -shared\\ -o\\ libfoo.so"
    )));
    assert!(!command_is_compile(Some("bash -c ./link.sh")));
}

/// A compiler reached THROUGH a shell still counts, because the rejection
/// above is positional and not a rule about shells appearing at all.
#[test]
fn a_compile_after_a_shell_wrapper_still_counts() {
    assert!(command_is_compile(Some("/bin/sh -c gcc -c a.c -o a.so")));
}

#[test]
fn no_command_and_unparseable_commands_do_not_claim_a_compile() {
    assert!(!command_is_compile(None));
    assert!(!command_is_compile(Some("gcc -c 'unterminated")));
}
