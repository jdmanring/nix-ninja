//! What a failed command printed, for a `-v` run.
//!
//! A configure test compiles a file that must fail and reads the reason:
//! CMake projects learn the processor from an `#error`. Nix quotes the last
//! `log-lines` lines of a failed step in its error, 25 unless set, and none
//! where its own logger already shows them (`-L` without a daemon). A step's
//! output is the one text that crosses the sandbox whole, so the command is
//! run once more with what it prints as its only output.

use super::*;
use nix_ninja_task::derived_file::split_encoded_list;

/// Whether ERR, a failed build's, lacks part of what the command printed. The
/// step names the command before it runs it, so a quote that holds that line
/// holds everything after it. A nested build's quote of such a line is quoted
/// again, so it does not start a line here.
fn cut_short(err: &str) -> bool {
    err.contains("failed with exit code") && !err.contains("\n> nix-ninja-task: Running: ")
}

/// The value of KEY in DRV's environment, empty where it has none.
fn text(drv: &Derivation, key: &[u8]) -> String {
    let v = drv.env.iter().find(|(k, _)| k.as_ref() == key);
    v.map(|(_, v)| String::from_utf8_lossy(v).into_owned())
        .unwrap_or_default()
}

/// The script a second run of DRV sources first: it makes the shell succeed
/// however the command ends, which leaves the command as it is for the task
/// binary's readers of it.
fn succeeding_prelude(drv: &Derivation) -> String {
    let own = text(drv, PRELUDE);
    let own = (!own.is_empty()).then(|| format!(". {}\n", shell_quote(Path::new(&own))));
    format!("trap 'exit 0' EXIT\n{}", own.unwrap_or_default())
}

const PRELUDE: &[u8] = nix_ninja_task::prelude::TASK_PRELUDE_VAR.as_bytes();

/// DRV with LOG, the transcript `-v` declares, as its only output.
fn output_only(mut drv: Derivation, log: &Path) -> Result<Derivation> {
    let name: OutputName = normalize_output(&log.to_string_lossy()).parse()?;
    drv.outputs.retain(|k, _| *k == name);
    anyhow::ensure!(!drv.outputs.is_empty(), "the step declares no transcript");
    let build_path = |entry: &str| entry.split(':').nth(1).map(PathBuf::from);
    let outputs = text(&drv, b"NIX_NINJA_OUTPUTS");
    let (kept, dropped): (Vec<&str>, Vec<&str>) =
        split_encoded_list(&outputs).partition(|e| build_path(e).as_deref() == Some(log));
    // The step makes the directories of the outputs it is given.
    let mut dirs = text(&drv, b"NIX_NINJA_MKDIRS");
    for dir in dropped
        .iter()
        .filter_map(|e| Some(build_path(e)?.parent()?.to_owned()))
    {
        dirs = format!("{dirs} {}", dir.display());
    }
    let mut set = |key: &'static [u8], v: String| drv.env.insert(key.into(), v.into_bytes().into());
    set(b"NIX_NINJA_OUTPUTS", kept.join(ENCODED_LIST_SEP));
    set(b"NIX_NINJA_MKDIRS", dirs.trim().to_string());
    drv.env.remove(&b"NIX_NINJA_REQUIRED_OUTPUTS"[..]);
    Ok(drv)
}

/// Prints to stdout, as ninja does, what the command of the failed step DRV
/// printed, where ERR lacks part of it.
pub(super) fn print_if_cut_short(
    rpc_client: &BuilderRpcClient,
    store_dir: &StoreDir,
    task: &Task,
    drv: &SingleDerivedPath,
    err: &anyhow::Error,
) -> Result<()> {
    let SingleDerivedPath::Opaque(path) = drv else {
        return Ok(());
    };
    if !cut_short(&format!("{err:#}")) {
        return Ok(());
    }
    let name = path.name().as_ref();
    let name = name.strip_suffix(".drv").unwrap_or(name).parse()?;
    let bytes = fs::read(path.to_absolute_path(store_dir))?;
    let mut drv = nix_builder_rpc_client::aterm::parse_derivation_aterm(store_dir, &bytes, name)
        .map_err(|e| anyhow!("parsing the step: {e}"))?;
    let log = verbose_log_path(task);
    let script = succeeding_prelude(&drv);
    let script = rpc_client.add_to_store_text("nix-ninja-output-only", script.as_bytes())?;
    let at = store_dir.display(&script).to_string();
    drv.env.insert(PRELUDE.into(), at.into_bytes().into());
    drv.inputs.insert(SingleDerivedPath::Opaque(script));
    let drv = rpc_client.add_drv_to_store(store_dir, &output_only(drv, &log)?)?;
    let log = new_built_file(SingleDerivedPath::Opaque(drv), log);
    for at in local::build_derived_files(rpc_client, store_dir, &[log])?.values() {
        std::io::Write::write_all(&mut std::io::stdout().lock(), &fs::read(at)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAIL: &str =
        "Cannot build 'x.drv'.\nReason: \u{1b}[31;1mbuilder failed with exit code 1\u{1b}[0m.\n";

    #[test]
    fn an_error_is_whole_only_with_the_line_that_names_the_command() {
        assert!(cut_short(TAIL));
        assert!(cut_short(&format!(
            "{TAIL}Last 25 log lines:\n> a.c:9: error"
        )));
        let whole =
            "Last 3 log lines:\n> nix-ninja-task: Running: /bin/sh -c \"cc\"\n> a.c:1: error";
        assert!(!cut_short(&format!("{TAIL}{whole}")));
        let nested = "Last 25 log lines:\n> > nix-ninja-task: Running: /bin/sh -c \"cc\"";
        assert!(cut_short(&format!("{TAIL}{nested}")));
        // A daemon that stopped answering has nothing more to say.
        assert!(!cut_short("daemon error: no reply in 300s"));
    }

    #[test]
    fn the_second_run_declares_the_transcript_alone_and_cannot_fail() {
        let env = |k: &'static [u8], v: &'static [u8]| (k.into(), v.into());
        let floating = || {
            DerivationOutput::CAFloating(ContentAddressMethodAlgorithm::NixArchive(
                harmonia_utils_hash::Algorithm::SHA256,
            ))
        };
        let drv = Derivation {
            name: "x".parse().unwrap(),
            outputs: ["d-a.o", "e-b.pcm", "d-a.o.nn-verbose-log"]
                .map(|o| (o.parse().unwrap(), floating()))
                .into(),
            inputs: Default::default(),
            platform: b"x86_64-linux"[..].into(),
            builder: b"/bin/sh"[..].into(),
            args: ["cc -c a.c", "--description=Building a.o", "--build-dir", "/b"]
                .map(|a| a.as_bytes().into())
                .into(),
            env: [
                env(
                    b"NIX_NINJA_OUTPUTS",
                    b"/1:d/a.o:d/a.o\n/2:e/b.pcm:e/b.pcm\n/3:d/a.o.nn-verbose-log:d/a.o.nn-verbose-log",
                ),
                env(b"NIX_NINJA_MKDIRS", b"m"),
                env(b"NIX_NINJA_REQUIRED_OUTPUTS", b"d/a.o"),
            ]
            .into(),
            structured_attrs: None,
        };
        assert_eq!(succeeding_prelude(&drv), "trap 'exit 0' EXIT\n");
        let got = output_only(drv, Path::new("d/a.o.nn-verbose-log")).unwrap();
        let names: Vec<_> = got.outputs.keys().map(|k| k.to_string()).collect();
        assert_eq!(names, ["d-a.o.nn-verbose-log"]);
        let env = |k: &[u8]| {
            let v = got.env.iter().find(|(n, _)| n.as_ref() == k);
            v.map(|(_, v)| String::from_utf8_lossy(v).into_owned())
        };
        assert_eq!(
            env(b"NIX_NINJA_OUTPUTS").unwrap(),
            "/3:d/a.o.nn-verbose-log:d/a.o.nn-verbose-log"
        );
        assert_eq!(env(b"NIX_NINJA_MKDIRS").unwrap(), "m d e");
        assert_eq!(env(b"NIX_NINJA_REQUIRED_OUTPUTS"), None);
        assert_eq!(&got.args[0][..], b"cc -c a.c");
    }
}
