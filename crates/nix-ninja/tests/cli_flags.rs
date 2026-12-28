//! NINJA'S FLAGS THAT THIS DRIVER DOES NOT IMPLEMENT MUST STILL PARSE.
//!
//! An unimplemented flag made clap exit 2 having built NOTHING, and a
//! consumer that does not read the exit status takes that as an answer.
//! meson-python's `_work_to_do` is the measured case: it runs `ninja -n`,
//! captures stdout without checking the status, greps for
//! `ninja: no work to do.`, finds nothing, and rebuilds on every import.
//! Five of ninja 1.13.2's options were rejected this way; `-n` is a feature
//! and is still absent, the other four are a compatibility surface.
//!
//! This asserts the SURFACE, not the behavior: that the driver accepts what
//! a caller may pass. What each flag then does is documented at its field.

use clap::Parser;
use nix_ninja::cli::Cli;

#[test]
fn the_compatibility_flags_parse() {
    for argv in [
        vec!["nix-ninja", "-k", "0", "target"],
        vec!["nix-ninja", "--quiet", "target"],
        vec!["nix-ninja", "-d", "stats", "target"],
        vec!["nix-ninja", "-w", "dupbuild=err", "target"],
        vec![
            "nix-ninja",
            "-k",
            "0",
            "--quiet",
            "-d",
            "stats",
            "-w",
            "dupbuild=err",
            "t",
        ],
    ] {
        assert!(
            Cli::try_parse_from(&argv).is_ok(),
            "a ninja flag this driver does not implement must not exit 2 \
             having done nothing: {argv:?}"
        );
    }
}

/// `Cli::plain` answers what clap does, or leaves the command line to clap.
#[test]
fn the_short_way_through_the_arguments_answers_as_clap_does() {
    let plain = |args: &[&str]| Cli::plain(args.iter().map(Into::into), |n| std::env::var_os(n));
    let clap = |args: &[&str]| Cli::try_parse_from([&["nix-ninja"], args].concat());
    for args in [
        &["-C", "src", "-f", "1.ninja", "a.o"][..],
        &["-v", "-j", "3", "a.o", "b.o"],
        &["-f", "x"],
        &["a b", ""],
        &[],
    ] {
        assert_eq!(plain(args), Some(clap(args).unwrap()), "{args:?}");
    }
    for args in [
        &["-Csrc", "a.o"][..],
        &["a.o", "-v"],
        &["-C", "a", "-C", "b"],
        &["-f", "-v"],
        &["-v", "-v"],
        &["-j", "x"],
        &["-j"],
        &["-"],
        &["--"],
        &["-t", "list"],
        &["--version"],
    ] {
        assert_eq!(plain(args), None, "{args:?}");
    }
    let drv = |name: &str| (name == "NIX_NINJA_DRV").then(|| "true".into());
    assert_eq!(Cli::plain(["a.o".into()].into_iter(), drv), None);
}

/// A generator reads ninja's version, a person or a script asks for this one's.
#[test]
fn each_version_is_answered_by_its_own_option() {
    let answer = |option: &str| {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_nix-ninja"));
        let out = cmd.env_clear().arg(option).output().unwrap();
        assert!(out.status.success(), "{option}");
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(answer("--version"), "1.10.0\n");
    let own = concat!(env!("CARGO_PKG_VERSION"), "\n");
    assert_eq!(answer("--nix-ninja-version"), own);
}

/// `-k`'s VALUE, which is the half this file can reach. ninja's default is
/// 1, meaning stop after the first failure; any other value asks to keep
/// going, and 0 means never stop.
///
/// WHAT THIS DOES NOT PIN: that anything READS the value. The bridge to
/// `NIX_NINJA_KEEP_GOING` sits inside `run`, past a daemon connection, so
/// deleting it leaves this test green - the shape this tree has shipped five
/// times. The wire belongs to `local/gates/ninja-flag-surface.sh`, which
/// drives the binary; asserting it here would need `run` split for the test's
/// benefit, which this project's notes refuse for a one-line decision.
#[test]
fn keep_going_carries_ninjas_semantics() {
    let default = Cli::try_parse_from(["nix-ninja", "t"]).unwrap();
    assert_eq!(default.keep_going, 1, "ninja stops after one failure");
    let zero = Cli::try_parse_from(["nix-ninja", "-k", "0", "t"]).unwrap();
    assert_eq!(zero.keep_going, 0, "-k 0 is never stop");
}

/// THE ONE THAT IS STILL MISSING, pinned so its absence is deliberate.
/// `-n` is a dry run: resolve, report what would run, build nothing. That is
/// the resolve half without the build half, and what "would run" means for
/// a driver whose outputs may substitute is a design question rather than a
/// print statement. Until it is answered, this records the gap.
#[test]
fn dry_run_is_still_unimplemented() {
    assert!(
        Cli::try_parse_from(["nix-ninja", "-n", "t"]).is_err(),
        "if -n now parses, implement the dry run and delete this test"
    );
}

/// `--collect` and `--install` hand back the outer derivation's output, so
/// outside one, or both at once, they are refused before anything is built.
#[test]
fn collect_and_install_are_refused_where_they_cannot_apply() {
    let dir = std::env::temp_dir().join(format!("nn-collect-flags-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("build.ninja"),
        "rule r\n  command = true\nbuild t: r\n",
    )
    .unwrap();
    let run = |args: &[&str], drv: bool| {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_nix-ninja"));
        cmd.current_dir(&dir).env_clear().args(args);
        if drv {
            cmd.env("NIX_NINJA_DRV", "true");
        }
        let out = cmd.output().unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (ok, err) = run(&["--collect", "t"], false);
    assert!(
        !ok && err.contains("apply only with NIX_NINJA_DRV"),
        "{err}"
    );
    let (ok, err) = run(&["--install", "true", "t"], false);
    assert!(
        !ok && err.contains("apply only with NIX_NINJA_DRV"),
        "{err}"
    );
    let (ok, err) = run(&["--collect", "--install", "true", "t"], true);
    assert!(!ok && err.contains("choose one"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `-f` names the file for a subtool too, as it does for ninja: `-t compdb`
/// read `build.ninja` whatever the flag said.
#[test]
fn compdb_reads_the_file_named_by_f() {
    let dir = std::env::temp_dir().join(format!("nn-compdb-f-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ninja = |src: &str| {
        format!("rule cc\n  command = cc -c $in -o $out\n  deps = gcc\nbuild a.o: cc {src}\n")
    };
    std::fs::write(dir.join("build.ninja"), ninja("default.c")).unwrap();
    std::fs::write(dir.join("other.ninja"), ninja("named.c")).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_nix-ninja"))
        .args(["-f", "other.ninja", "-t", "compdb"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("named.c") && !text.contains("default.c"),
        "{text}"
    );
}
