//! Local edges: the few edges the outer driver runs itself, in the package
//! sandbox, instead of emitting a task derivation for them.
//!
//! qtwebengine's CMake layer drives a second build system. A `cmake -P
//! QtGnGen.cmake` edge runs gn, which writes a whole build.ninja tree under
//! `src/core/Release/x86_64` that no edge declares, and a later edge runs
//! `ninja -C` over that tree. As task derivations both are wrong by
//! construction: the generator's tree stays in its task's output, and the
//! nested ninja runs in a sandbox with no daemon and none of that tree. Run
//! here, the generator writes into the build dir and the nested ninja is the
//! consumer's own drop-in, so every translation unit under it still becomes
//! its own derivation.
//!
//! The class is closed and named, never a shape: a member is added with the
//! edge that needs it.
//!
//! rutabaga_gfx 0.1.6 is the third: meson runs `ffi/build.sh`, which runs
//! `cargo build` over a crate with a path dependency on its parent, the
//! vendored registry the package's cargo setup hook copied into the build
//! tree and the `.cargo/config.toml` it wrote above it. As a task the edge
//! carried the two scripts and four crate files and died `failed to read
//! /build/crosvm/rutabaga_gfx/Cargo.toml` (B). What cargo reads is open
//! (every path dependency, every build script's own lookups), and the
//! package sandbox already holds all of it. Corrosion, the CMake module that
//! builds crates, writes the same run as `cmake -E env ... cargo rustc`.

//! The last is every step of an ExternalProject that CMake configures for
//! Ninja. Its configure step runs a whole second CMake project, which looks up
//! compilers, tools and packages in the environment the outer one had, and a
//! task has none of it (corrosion 0.6.1's install test: `No CMAKE_C_COMPILER
//! could be found`). Its build step is a nested ninja, so run here each
//! translation unit is its own derivation instead of one task for the project.

use crate::task::command_argv;

/// Disables every member, for a gate's negative control.
pub(crate) const DISABLE_VAR: &str = "NIX_NINJA_NO_LOCAL_EDGES";

/// The width a nested driver runs at: the job permits the outer runner holds
/// while the edge runs. Read ahead of `-j`, since qtwebengine bakes the
/// configure machine's `-j3` into the command.
pub(crate) const JOBS_VAR: &str = "NIX_NINJA_LOCAL_EDGE_JOBS";

/// The gn generator scripts a `cmake -P` member runs.
const GN_SCRIPTS: [&str; 2] = ["/cmake/QtGnGen.cmake", "/cmake/QtGnCredits.cmake"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Member {
    /// `ninja -C <dir>` where `ninja` is the consumer's drop-in.
    NestedNinja,
    /// `cmake -P <...>/cmake/QtGnGen.cmake` and its credits sibling.
    GnScript,
    /// `cargo build` or `cargo rustc`, run by the command, by a script it
    /// runs or by the command meson pickled for it.
    CargoBuild,
    /// A step of an ExternalProject configured for Ninja, known by its stamp
    /// (`external_project_on_ninja`) and not by its command.
    ExternalProjectStep,
}

impl std::fmt::Display for Member {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Member::NestedNinja => "nested ninja",
            Member::GnScript => "gn generator",
            Member::CargoBuild => "cargo build",
            Member::ExternalProjectStep => "ExternalProject step",
        })
    }
}

/// Whether `cmdline` is a local edge, and which member.
///
/// `drop_in_set` is whether `NN_NIX_NINJA` is set, the consumer's mark that
/// `ninja` on PATH is its drop-in; `is_drop_in` answers whether a program
/// word names the same file as that `ninja`; `runs_cargo` whether a
/// script the command runs, or the command meson wrapped, builds with `cargo`
/// (`script_bare_programs`, `meson_exe_builds_with_cargo`). All are
/// parameters so the predicate reads nothing from the process.
pub(crate) fn local_edge(
    cmdline: &str,
    drop_in_set: bool,
    is_drop_in: impl Fn(&str) -> bool,
    runs_cargo: bool,
) -> Option<Member> {
    if runs_cargo {
        return Some(Member::CargoBuild);
    }
    let raw: Vec<&str> = command_argv(cmdline)?.collect();
    let words = deps_infer::words::split(&raw.join(" ")).ok()?;
    // CMake joins a rule's COMMANDs with `&&`, and any of them can be the one:
    // qtwebengine builds gn by `python gen.py ... && ninja -C <dir> gn`.
    words
        .split(|w| w == "&&")
        .find_map(|command| member(command, drop_in_set, &is_drop_in))
}

/// Which member one command is, its words already split.
fn member(
    words: &[String],
    drop_in_set: bool,
    is_drop_in: impl Fn(&str) -> bool,
) -> Option<Member> {
    let (program, args) = words.split_first()?;
    let mut program = program.as_str();
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    if basename(program) == "cmake" {
        if args.get(..2) == Some(&["-E", "env"]) {
            // `cmake -E env [NAME=VALUE | --unset=NAME | --modify ...]... [--]
            // command`: the program is the first word none of those. A name
            // need not be a shell's (`CC_x86_64-unknown-linux-gnu`).
            let mut rest = args[2..].iter();
            program = loop {
                match *rest.next()? {
                    "--" => break rest.next()?,
                    "--modify" => {
                        rest.next();
                    }
                    w if w.contains('=') => {}
                    w => break w,
                }
            };
            args = rest.copied().collect();
        } else {
            let script = args
                .iter()
                .position(|a| *a == "-P")
                .and_then(|i| args.get(i + 1))?;
            return GN_SCRIPTS
                .iter()
                .any(|s| script.ends_with(s))
                .then_some(Member::GnScript);
        }
    }
    // The subcommand is the first word that is no flag or `+toolchain`; a
    // flag taking a value before it (`--manifest-path x build`) reads as no
    // member, and the edge stays a task.
    if basename(program) == "cargo" {
        let sub = args.iter().find(|a| !a.starts_with(['-', '+']));
        return matches!(sub, Some(&"build" | &"rustc")).then_some(Member::CargoBuild);
    }
    let names_dir = args.iter().enumerate().any(|(i, a)| {
        (*a == "-C" && args.get(i + 1).is_some()) || a.len() > 2 && a.starts_with("-C")
    });
    (drop_in_set && names_dir && is_drop_in(program)).then_some(Member::NestedNinja)
}

fn basename(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

#[cfg(test)]
mod tests {
    use super::{local_edge, Member};

    const DROP_IN: &str = "/nix/store/xnr8x7dgl8za86ib6w1n4qp8i984y50f-nix-ninja-hook/bin/ninja";

    /// qtwebengine build.ninja:750, verbatim but for the store hashes.
    const NESTED: &str = "cd /build/qtwebengine-everywhere-src-6.11.2/build/src/core && \
        /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake -E env \
        NODEJS_EXECUTABLE=/nix/store/gxq2cd70i077rah1d4hkzc1lpq8q4pv8-nodejs-24.21.0/bin/node \
        /nix/store/xnr8x7dgl8za86ib6w1n4qp8i984y50f-nix-ninja-hook/bin/ninja -j3 \
        -C /build/qtwebengine-everywhere-src-6.11.2/build/src/core/Release/x86_64 QtWebEngineCore";

    /// qtwebengine build.ninja:735, the gn run.
    const GN_GEN: &str = "cd /build/qtwebengine-everywhere-src-6.11.2/build && \
        /nix/store/7yy1d055r9sdx22r02bqbpb0x66ms3m4-cmake-4.4.3/bin/cmake \
        -DBUILD_DIR=/build/qtwebengine-everywhere-src-6.11.2/build/src/core/Release/x86_64 \
        -DSOURCE_DIR=/build/qtwebengine-everywhere-src-6.11.2/src/core -DMODULE=core \
        -DQT_HOST_PATH= -DGN_THREADS= -DQT_ALLOW_SYMLINK_IN_PATHS=OFF \
        -P /build/qtwebengine-everywhere-src-6.11.2/cmake/QtGnGen.cmake";

    fn is_drop_in(p: &str) -> bool {
        p == DROP_IN
    }

    #[test]
    fn the_nested_ninja_under_cmake_env_is_a_member() {
        assert_eq!(
            local_edge(NESTED, true, is_drop_in, false),
            Some(Member::NestedNinja)
        );
        // Bare, with the `-C` joined.
        assert_eq!(
            local_edge(&format!("{DROP_IN} -Csub all"), true, is_drop_in, false),
            Some(Member::NestedNinja)
        );
    }

    #[test]
    fn both_gn_scripts_are_members() {
        assert_eq!(
            local_edge(GN_GEN, false, is_drop_in, false),
            Some(Member::GnScript)
        );
        let credits = GN_GEN.replace("QtGnGen.cmake", "QtGnCredits.cmake");
        assert_eq!(
            local_edge(&credits, false, is_drop_in, false),
            Some(Member::GnScript)
        );
    }

    /// qtwebengine 6.140.0's gn, verbatim but for the store hashes and the
    /// compiler flags: the generator first, then the ninja over its tree.
    #[test]
    fn a_member_behind_another_command_is_a_member() {
        let gn = format!(
            "cd /build/source/build/src/gn && /nix/store/x-python3-3.14.10-env/bin/python3.14 \
             /build/source/src/3rdparty/gn/build/gen.py --out-path /build/source/build/src/gn/Release \
             --platform linux && {DROP_IN} -j8 -C /build/source/build/src/gn/Release gn"
        );
        assert_eq!(
            local_edge(&gn, true, is_drop_in, false),
            Some(Member::NestedNinja)
        );
        // The `-C` belongs to the command it is written in.
        let split = format!("{DROP_IN} all && make -C sub");
        assert_eq!(local_edge(&split, true, is_drop_in, false), None);
    }

    /// A real ninja is not the consumer's drop-in, whatever its argv.
    #[test]
    fn a_ninja_that_is_not_the_drop_in_is_not() {
        let other = NESTED.replace(DROP_IN, "/nix/store/aaaa-ninja-1.13.2/bin/ninja");
        assert_eq!(local_edge(&other, true, is_drop_in, false), None);
    }

    #[test]
    fn a_cmake_script_of_another_name_is_not() {
        let other = GN_GEN.replace("QtGnGen.cmake", "QtGnHelpers.cmake");
        assert_eq!(local_edge(&other, true, is_drop_in, false), None);
        // The script's NAME decides, not a substring elsewhere on the line.
        let mentioned = format!("{} -DX=/s/cmake/QtGnGen.cmake", other);
        assert_eq!(local_edge(&mentioned, true, is_drop_in, false), None);
    }

    /// rutabaga_gfx 0.1.6's ffi edge (task `cwm8yynz`, B): its `build.sh`
    /// runs cargo, which `script_bare_programs` reads from the script text;
    /// a bare `cargo build` is a member too. Controls: the same command with
    /// a script that runs no cargo, and cargo without `build`.
    #[test]
    fn a_cargo_build_is_a_member() {
        let ffi = "/build/crosvm/rutabaga_gfx/ffi/build.sh gfxstream \
            /build/crosvm/rutabaga_gfx/ffi/build librutabaga_gfx_ffi.so 0.1.6 debug ''";
        let dir = std::env::temp_dir().join(format!("nn-cargo-edge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("build.sh");
        std::fs::write(
            &script,
            "#!/bin/bash\nFEATURES=\"$1\"\nTARGET_DIR=\"$2\"\n\
             CARGO_TARGET_DIR=\"$TARGET_DIR\" cargo build --features=\"$FEATURES\" --target-dir=\"$TARGET_DIR\"\n\
             cp x86_64-unknown-linux-gnu/debug/librutabaga_gfx_ffi.so librutabaga_gfx_ffi.so.0.1.6\n",
        )
        .unwrap();
        let cmd = ffi.replace(
            "/build/crosvm/rutabaga_gfx/ffi/build.sh",
            &script.display().to_string(),
        );
        let runs = crate::task::script_bare_programs(&cmd)
            .iter()
            .any(|p| p == "cargo");
        std::fs::write(&script, "#!/bin/bash\ncp a b\n").unwrap();
        let other = crate::task::script_bare_programs(&cmd)
            .iter()
            .any(|p| p == "cargo");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(runs && !other);
        assert_eq!(
            local_edge(&cmd, false, is_drop_in, runs),
            Some(Member::CargoBuild)
        );
        assert_eq!(local_edge(&cmd, false, is_drop_in, other), None);
        let bare = "cd /build/s && /nix/store/x-cargo-1.99.1/bin/cargo build --release";
        assert_eq!(
            local_edge(bare, false, is_drop_in, false),
            Some(Member::CargoBuild)
        );
        let meta = "/nix/store/x-cargo-1.99.1/bin/cargo metadata --format-version 1";
        assert_eq!(local_edge(meta, false, is_drop_in, false), None);
        // `build` as an argument of another subcommand is not a build.
        let run = "/nix/store/x-cargo-1.99.1/bin/cargo run -- build";
        assert_eq!(local_edge(run, false, is_drop_in, false), None);
        // Corrosion 0.6.1, verbatim but for the store hashes and fewer names.
        let corrosion = "cd /build/s/test/rustflags && /nix/store/x-cmake-4.5.0/bin/cmake -E env \
            CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/nix/store/x-gcc-wrapper-16.2.0/bin/gcc \
            CC_x86_64-unknown-linux-gnu=/nix/store/x-gcc-wrapper-16.2.0/bin/gcc \
            \"RUSTFLAGS=-C strip=none\" CARGO_BUILD_RUSTC=/nix/store/x-rustc-wrapper-1.99.1/bin/rustc \
            /nix/store/x-cargo-1.99.1/bin/cargo rustc --lib --package rustflags \
            --manifest-path /build/s/test/rustflags/Cargo.toml -- -Cdefault-linker-libraries=yes";
        assert_eq!(
            local_edge(corrosion, false, is_drop_in, false),
            Some(Member::CargoBuild)
        );
        let clean = corrosion.replace("cargo rustc", "cargo clean");
        assert_eq!(local_edge(&clean, false, is_drop_in, false), None);
        let tc = "cargo +nightly build -p ffi";
        assert_eq!(
            local_edge(tc, false, is_drop_in, false),
            Some(Member::CargoBuild)
        );
    }

    #[test]
    fn without_nn_nix_ninja_the_drop_in_is_not() {
        assert_eq!(local_edge(NESTED, false, is_drop_in, false), None);
    }

    /// The pair the guard reads: drop-in and `-C`. Without `-C` the drop-in
    /// builds the outer tree itself.
    #[test]
    fn the_drop_in_without_a_directory_is_not() {
        let no_dir = NESTED.replace(" -C ", " ");
        assert_eq!(local_edge(&no_dir, true, is_drop_in, false), None);
    }
}
