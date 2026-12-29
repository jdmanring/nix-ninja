//! What earlier runs built and placed, for the question ninja asks of its log.
//!
//! A package can put a file of its own over a built one, or change a file in a
//! directory that a step wrote. ninja leaves it there until the step has to run
//! again, and every step after it reads what is there. `Runner::runs_again` asks
//! by ninja's rule whether it has to, from what is recorded here: when the step
//! was last built and by which command.
//!
//! Which files were replaced, the stamps here say. Inside a build, where a pass
//! follows the one before it, `configure_state` also finds an edit that kept its
//! stamp.

use crate::configure_state::stamp;
use std::collections::BTreeMap;
use std::io::{BufWriter, Write};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const RECORD: &str = "made.v1";
/// When a run began that is placing its outputs, for as long as it does.
const PLACING: &str = "placing";

/// What is known of a step from the last run that built it.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Last {
    /// When that run began, in nanoseconds: what ninja's log has.
    pub at: i64,
    /// The same of the last run in which ninja, too, would have run it.
    pub made: i64,
    /// The same of the run in which its derivation became what it is.
    pub derived: i64,
    /// The hash of its command.
    pub command: u64,
    /// It left something beside its outputs, for which they do not answer.
    pub beside: bool,
}

#[derive(Clone, Default, PartialEq, Debug)]
struct Step {
    drv: String,
    last: Last,
    /// The files it left, each with its stamp then.
    files: Vec<(String, String)>,
}

#[derive(Default)]
struct Before {
    build_dir: PathBuf,
    /// Whether this is a run outside a build.
    outside: bool,
    /// Where a pass inside one keeps what it set aside.
    aside: PathBuf,
    /// By their outputs, as `configure_state` keys them.
    steps: BTreeMap<String, Step>,
    /// The outputs of a step a file of which changed.
    changed: rustc_hash::FxHashSet<String>,
    kept: rustc_hash::FxHashSet<String>,
    /// The outputs of a step a file of which changed and that is made again.
    again: rustc_hash::FxHashSet<String>,
    /// Steps a file of which is gone.
    gone: rustc_hash::FxHashSet<String>,
    /// The files that are.
    gone_files: rustc_hash::FxHashSet<String>,
    /// Steps that ninja, too, would run.
    anew: rustc_hash::FxHashSet<String>,
    /// The step that makes an output, once asked for.
    maker: std::cell::OnceCell<rustc_hash::FxHashMap<String, String>>,
    /// The steps this run came to, each with the hash of its command.
    met: BTreeMap<String, u64>,
}

static BEFORE: Mutex<Option<Before>> = Mutex::new(None);

/// Reads the record in `state` and looks at each file it names. A record that
/// does not parse is none: this run then writes its own.
pub fn read(state: &Path, build_dir: &Path, outside: bool) {
    let steps = std::fs::read_to_string(state.join(RECORD)).map_or_else(|_| None, |t| parse(&t));
    let steps = steps.unwrap_or_default();
    let mut changed = rustc_hash::FxHashSet::default();
    // A run that was stopped over it placed what is newer than its beginning.
    let stopped = std::fs::read_to_string(state.join(PLACING)).ok();
    let stopped: Option<i64> = stopped.and_then(|t| t.parse().ok());
    let is_ours = |m: &std::fs::Metadata| {
        let written = m.mtime() * 1_000_000_000 + m.mtime_nsec();
        stopped.is_some_and(|began| written >= began)
    };
    let mut gone = rustc_hash::FxHashSet::default();
    let mut gone_files = rustc_hash::FxHashSet::default();
    for (key, step) in &steps {
        let mut moved = false;
        for (st, rel) in &step.files {
            match std::fs::symlink_metadata(build_dir.join(rel)) {
                Ok(m) => moved |= stamp(&m) != *st && !is_ours(&m),
                Err(_) => {
                    moved = true;
                    gone.insert(key.clone());
                    gone_files.insert(rel.clone());
                }
            }
        }
        if moved {
            changed.extend(key.split('\0').map(str::to_string));
        }
    }
    *BEFORE.lock().unwrap() = Some(Before {
        build_dir: build_dir.to_path_buf(),
        outside,
        aside: state.join("aside"),
        steps,
        changed,
        gone,
        gone_files,
        ..Default::default()
    });
}

fn parse(text: &str) -> Option<BTreeMap<String, Step>> {
    let mut steps: BTreeMap<String, Step> = BTreeMap::new();
    let mut last: Option<(String, Step)> = None;
    for line in text.lines() {
        match line.split_once('\t')? {
            ("", file) => {
                let (st, rel) = file.split_once('\t')?;
                let step = &mut last.as_mut()?.1;
                step.files.push((st.to_string(), rel.to_string()));
            }
            (drv, rest) => {
                let mut fields = rest.splitn(6, '\t');
                let step = Step {
                    drv: drv.to_string(),
                    last: Last {
                        at: fields.next()?.parse().ok()?,
                        made: fields.next()?.parse().ok()?,
                        derived: fields.next()?.parse().ok()?,
                        command: u64::from_str_radix(fields.next()?, 16).ok()?,
                        beside: fields.next()? == "1",
                    },
                    files: Vec::new(),
                };
                let key = fields.next()?;
                if key.split('\0').any(str::is_empty) {
                    return None;
                }
                steps.extend(last.replace((key.to_string(), step)));
            }
        }
    }
    steps.extend(last);
    Some(steps)
}

/// Whether anything that an earlier run placed was replaced since.
pub fn any_replaced() -> bool {
    let before = BEFORE.lock().unwrap();
    before.as_ref().is_some_and(|b| {
        !b.changed.is_empty() || !b.outside && crate::configure_state::any_replaced()
    })
}

/// Whether the package replaced one of `outputs`.
pub fn is_replaced(outputs: &[PathBuf]) -> bool {
    let before = BEFORE.lock().unwrap();
    before.as_ref().is_some_and(|b| {
        let is_changed = |o: &PathBuf| o.to_str().is_some_and(|o| b.changed.contains(o));
        outputs.iter().any(is_changed) || !b.outside && crate::configure_state::is_replaced(outputs)
    })
}

/// Whether one of `outputs` itself was taken out. Inside a build the configure
/// step's version may be in its place by now.
pub fn is_gone(outputs: &[PathBuf]) -> bool {
    let before = BEFORE.lock().unwrap();
    let is_gone = |b: &Before, o: &PathBuf| o.to_str().is_some_and(|o| b.gone_files.contains(o));
    before
        .as_ref()
        .is_some_and(|b| outputs.iter().any(|o| is_gone(b, o)))
}

/// What is known of the step with `outputs`, which has this command now.
pub fn last(outputs: &[PathBuf]) -> Option<Last> {
    let before = BEFORE.lock().unwrap();
    let key = crate::configure_state::task_key(outputs)?;
    Some(before.as_ref()?.steps.get(&key)?.last)
}

/// The start of this run in nanoseconds, as placed files are stamped with it: by
/// the file system's clock, which can be behind the exact one.
fn began() -> i64 {
    let start = crate::ninja_state::started().unwrap_or_else(std::time::SystemTime::now);
    let start = start.duration_since(std::time::UNIX_EPOCH);
    start.map_or(0, |d| d.as_nanos() as i64)
}

impl Before {
    /// The step that makes `output`, or the directory it is in.
    fn maker(&self, output: &str) -> Option<&Step> {
        let maker = self.maker.get_or_init(|| {
            let outputs = |key: &String| {
                let of = key.split('\0').map(|o| (o.to_string(), key.clone()));
                of.collect::<Vec<_>>()
            };
            self.steps.keys().flat_map(outputs).collect()
        });
        let mut at = output;
        loop {
            if let Some(key) = maker.get(at) {
                return self.steps.get(key);
            }
            at = at.rsplit_once('/')?.0;
        }
    }
}

/// When a step last made `output` anew, as far as earlier runs know.
pub fn made(output: &str) -> Option<i64> {
    let before = BEFORE.lock().unwrap();
    Some(before.as_ref()?.maker(output)?.last.made)
}

/// For each of `files`, when the derivation that makes it became what it is,
/// where that was after some step was last come to: a run of some targets made
/// it otherwise, and what other steps have of it is from before.
pub fn derived_since<'a>(files: impl Iterator<Item = &'a str>) -> Option<Vec<i64>> {
    let before = BEFORE.lock().unwrap();
    let before = before.as_ref()?;
    let newest = before.steps.values().map(|s| s.last.derived).max()?;
    let oldest = before.steps.values().map(|s| s.last.at).min()?;
    let of = |f| before.maker(f).map_or(0, |s| s.last.derived);
    (newest > oldest).then(|| files.map(of).collect())
}

/// Whether the step with `outputs` is another than an earlier run recorded.
pub fn came_out_otherwise(outputs: &[PathBuf]) -> bool {
    let before = BEFORE.lock().unwrap();
    let Some(before) = before.as_ref().filter(|b| !b.steps.is_empty()) else {
        return false;
    };
    crate::configure_state::task_key(outputs).is_some_and(|key| {
        let now = crate::configure_state::emitted(&key);
        now.is_some() && now.as_ref() != before.steps.get(&key).map(|s| &s.drv)
    })
}

/// The files of the steps that the graph does not have, `is_made` saying whether
/// it makes an output. Another build file, or configure run again, leaves them
/// there, and a step that names one reads it.
pub fn of_no_step(is_made: impl Fn(&str) -> bool) -> Vec<String> {
    let before = BEFORE.lock().unwrap();
    let steps = before.iter().flat_map(|b| &b.steps);
    let gone = steps.filter(|(key, _)| !key.split('\0').any(&is_made));
    let files = gone.flat_map(|(_, step)| &step.files);
    files.map(|(_, rel)| rel.clone()).collect()
}

/// Notes that ninja, too, would have run the step with `outputs`.
pub fn note_made(outputs: &[PathBuf]) {
    if let Some(before) = BEFORE.lock().unwrap().as_mut() {
        before
            .anew
            .extend(crate::configure_state::task_key(outputs));
    }
}

/// Notes that this run came to the step with `outputs`.
pub fn note(outputs: &[PathBuf], command: impl FnOnce() -> u64) {
    if let Some(before) = BEFORE.lock().unwrap().as_mut() {
        if let Some(key) = crate::configure_state::task_key(outputs) {
            before.met.insert(key, command());
        }
    }
}

/// When a file that a depfile names was made. One in a directory that a step
/// writes is as new as that step where it is as placed: placing it gave it the
/// time of that, which is after the step that read it was done.
pub fn made_or_written(name: &str) -> Option<i64> {
    let as_placed = |before: &Before| {
        let step = before.maker(name)?;
        let (st, _) = step.files.iter().find(|(_, rel)| rel == name)?;
        let there = std::fs::symlink_metadata(before.build_dir.join(name));
        let there = there.or_else(|_| std::fs::symlink_metadata(before.aside.join(name)));
        there
            .is_ok_and(|m| stamp(&m) == *st)
            .then_some(step.last.made)
    };
    let made = BEFORE.lock().unwrap().as_ref().and_then(as_placed);
    made.or_else(|| written(Path::new(name)))
}

/// When `path` was written, wherever this pass has it. None: it is gone.
pub fn written(path: &Path) -> Option<i64> {
    let before = BEFORE.lock().unwrap();
    let before = before.as_ref()?;
    let there = crate::ninja_state::mtime_ns(&before.build_dir.join(path));
    there.or_else(|| crate::ninja_state::mtime_ns(&before.aside.join(path)))
}

/// What the depfile that a step left at `path` names.
pub fn depfile_inputs(path: &Path) -> Option<Vec<String>> {
    let before = BEFORE.lock().unwrap();
    let before = before.as_ref()?;
    let there = crate::ninja_state::depfile_inputs(&before.build_dir.join(path));
    there.or_else(|| crate::ninja_state::depfile_inputs(&before.aside.join(path)))
}

/// Whether the files of the step with `outputs`, one of which was replaced,
/// stay as they are; `again` says that ninja would run the step.
pub fn keeps(outputs: &[PathBuf], again: bool) -> bool {
    let mut before = BEFORE.lock().unwrap();
    let Some(before) = before.as_mut() else {
        return false;
    };
    let Some(key) = crate::configure_state::task_key(outputs) else {
        return false;
    };
    let beside = before.steps.get(&key).is_some_and(|s| s.last.beside);
    let keeps = !again && !beside;
    let name = outputs.first().map(|o| o.display().to_string());
    let name = name.unwrap_or_default();
    let why = match (keeps, again) {
        (true, _) => "is kept",
        (_, true) => "is made again: its step has to run",
        _ => "is made again: its step leaves more than the files it declares",
    };
    if !again || !before.gone.contains(&key) {
        eprintln!("nix-ninja: {name} was replaced since an earlier run placed it, and {why}");
    }
    if keeps {
        before.kept.insert(key);
    } else {
        before.again.extend(key.split('\0').map(str::to_string));
    }
    if !before.outside {
        crate::configure_state::note_replaced(outputs, keeps);
    }
    keeps
}

/// Notes that this run begins to place its outputs.
pub fn placing(state: &Path) -> std::io::Result<()> {
    let before = BEFORE.lock().unwrap();
    if !before.as_ref().is_some_and(|b| b.outside) {
        return Ok(());
    }
    std::fs::create_dir_all(state)?;
    std::fs::write(state.join(PLACING), began().to_string())
}

/// Makes way for `output`, a directory that is about to be placed: a file that
/// is there is left alone (`create_symlinks`), and those of the last run would
/// stand for the new ones. Only what that run placed goes, and only where the
/// step came out otherwise or its files were changed.
pub fn make_way(output: &Path) -> std::io::Result<()> {
    let before = BEFORE.lock().unwrap();
    let (Some(before), Some(output)) = (before.as_ref(), output.to_str()) else {
        return Ok(());
    };
    let step = |(key, _): &(&String, &Step)| key.split('\0').any(|o| o == output);
    let Some((key, step)) = before.steps.iter().find(step) else {
        return Ok(());
    };
    let same = crate::configure_state::emitted(key).as_ref() == Some(&step.drv);
    if before.kept.contains(key) || same && !before.again.contains(output) {
        return Ok(());
    }
    let files = step.files.iter().map(|(_, rel)| Path::new(rel));
    remove_below(&before.build_dir, Path::new(output), files, began())
}

/// Removes those of `files` that are below `output`, but for what this run, which
/// `began` then, has placed there under its own name. A directory of it that is a link now was put
/// there by somebody else, and what it leads to is not ours.
fn remove_below<'a>(
    build_dir: &Path,
    output: &Path,
    files: impl Iterator<Item = &'a Path>,
    began: i64,
) -> std::io::Result<()> {
    let root = build_dir.canonicalize()?;
    for rel in files.filter(|rel| rel.starts_with(output) && *rel != output) {
        let Some(dir) = rel.parent() else { continue };
        let is_ours = |real: PathBuf| real == root.join(dir);
        if !build_dir.join(dir).canonicalize().is_ok_and(is_ours) {
            continue;
        }
        if crate::ninja_state::mtime_ns(&build_dir.join(rel)).is_some_and(|t| t >= began) {
            continue;
        }
        match std::fs::remove_file(build_dir.join(rel)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Records what this run built and placed. A step it did not come to, or whose
/// files stayed, keeps the record it had, and so does one that failed.
pub fn write(state: &Path) -> std::io::Result<()> {
    let Some(before) = BEFORE.lock().unwrap().take() else {
        return Ok(());
    };
    let began = began();
    let mut steps = before.steps;
    // A directory that stays can hold a file that another step made anew.
    if !before.kept.is_empty() {
        let made = before.met.keys().filter(|k| !before.kept.contains(*k));
        let made: rustc_hash::FxHashSet<&str> = made.flat_map(|k| k.split('\0')).collect();
        let kept = steps.iter_mut().filter(|(k, _)| before.kept.contains(*k));
        let files = kept.flat_map(|(_, step)| &mut step.files);
        for (st, rel) in files.filter(|(_, rel)| made.contains(&**rel)) {
            if let Ok(meta) = std::fs::symlink_metadata(before.build_dir.join(rel)) {
                *st = stamp(&meta);
            }
        }
    }
    for (key, command) in &before.met {
        if before.kept.contains(key) {
            continue;
        }
        let mut files = Vec::new();
        let mut outputs: Vec<&str> = key.split('\0').collect();
        outputs.sort_unstable();
        outputs.dedup();
        for output in outputs {
            for e in walkdir::WalkDir::new(before.build_dir.join(output))
                .sort_by_file_name()
                .into_iter()
                .flatten()
                .filter(|e| !e.file_type().is_dir())
            {
                let rel = e.path().strip_prefix(&before.build_dir).ok();
                let rel = rel.and_then(|r| r.to_str()).filter(|r| !r.contains('\n'));
                if let (Some(rel), Ok(meta)) = (rel, std::fs::symlink_metadata(e.path())) {
                    files.push((stamp(&meta), rel.to_string()));
                }
            }
        }
        // Left in the store: a file there now is not this step's. A tab or a
        // newline is refused as a key by `task_key` and would move the fields
        // that follow it, so no such name reaches here.
        if files.is_empty() {
            steps.remove(key);
            continue;
        }
        let earlier = steps.get(key);
        let drv = crate::configure_state::emitted(key);
        let drv = drv.or_else(|| earlier.map(|s| s.drv.clone()));
        let Some(drv) = drv else { continue };
        // The step came out otherwise and its files are the earlier run's.
        if earlier.is_some_and(|s| s.drv != drv && s.files == files) {
            continue;
        }
        let same = earlier.filter(|s| s.drv == drv);
        let stands = earlier.filter(|_| !before.anew.contains(key));
        let last = Last {
            at: began,
            made: stands.map_or(began, |s| s.last.made),
            derived: same.map_or(began, |s| s.last.derived),
            command: *command,
            beside: crate::configure_state::leaves_more(key),
        };
        steps.insert(key.clone(), Step { drv, last, files });
    }
    let path = state.join(RECORD);
    let tmp = crate::local::unique_sibling(&path);
    let mut f = BufWriter::new(std::fs::File::create(&tmp)?);
    for (key, Step { drv, last, files }) in &steps {
        let beside = u8::from(last.beside);
        let (at, made, derived) = (last.at, last.made, last.derived);
        let command = last.command;
        writeln!(
            f,
            "{drv}\t{at}\t{made}\t{derived}\t{command:x}\t{beside}\t{key}"
        )?;
        for (st, rel) in files {
            writeln!(f, "\t{st}\t{rel}")?;
        }
    }
    f.flush()?;
    drop(f);
    std::fs::rename(&tmp, &path)?;
    match std::fs::remove_file(state.join(PLACING)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record cut short, by a full disk or a kill, is no record.
    #[test]
    fn a_record_reads_back_or_not_at_all() {
        let step = |drv: &str, files: &[&str]| Step {
            drv: drv.into(),
            last: Last {
                at: 12,
                made: 9,
                derived: 7,
                command: 0xab,
                beside: drv == "/s/b.drv",
            },
            files: files
                .iter()
                .map(|f| ("1.2 3".into(), f.to_string()))
                .collect(),
        };
        let text = "/s/a.drv\t12\t9\t7\tab\t0\tdir\n\
                    \t1.2 3\tdir/x\n\t1.2 3\tdir/y z\n\
                    /s/b.drv\t12\t9\t7\tab\t1\ta\0b\n";
        let steps = parse(text).unwrap();
        assert_eq!(steps["dir"], step("/s/a.drv", &["dir/x", "dir/y z"]));
        assert_eq!(steps["a\0b"], step("/s/b.drv", &[]));
        assert_eq!(steps.len(), 2);
        for bad in [
            "/s/a.drv",
            "\t1.2 3\tx\n",
            "/s/a.drv\tdir\n\t1.2 3\tdir/x\n",
            // An empty output would make one more separator, not an output.
            "/s/a.drv\t12\t9\t7\tab\t0\t\0a\n",
            "/s/a.drv\t12\t9\t7\tab\t0\ta\0\n",
        ] {
            assert!(parse(bad).is_none(), "{bad:?}");
        }
    }

    /// A run that was stopped after it had stamped its files is known by the
    /// time they carry, which can be before the one its process read.
    #[test]
    fn a_stopped_run_is_told_by_the_time_it_stamps_files_with() {
        let _g = crate::configure_state::PASS_TEST_LOCK.lock().unwrap();
        let top = std::env::temp_dir().join(format!("nn-placing-{}", std::process::id()));
        let (build, state) = (top.join("b"), top.join("s"));
        std::fs::create_dir_all(&build).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(
            state.join(RECORD),
            "/s/a.drv\t1\t1\t1\tab\t0\ta\n\t1.2 3\ta\n",
        )
        .unwrap();
        for (behind, replaced) in [(0, false), (1, true)] {
            read(&state, &build, true);
            let start = crate::ninja_state::mark_start(&build).unwrap();
            placing(&state).unwrap();
            let file = std::fs::File::create(build.join("a")).unwrap();
            let at = start - std::time::Duration::from_nanos(behind);
            file.set_modified(at).unwrap();
            read(&state, &build, true);
            assert_eq!(any_replaced(), replaced, "{behind} ns before the start");
        }
        *BEFORE.lock().unwrap() = None;
        std::fs::remove_dir_all(&top).unwrap();
    }

    /// A header in a step's directory is as new as the step while it is as it
    /// was placed, and one put there since as its own time says.
    #[test]
    fn a_header_in_a_step_s_directory_is_as_new_as_the_step() {
        let _g = crate::configure_state::PASS_TEST_LOCK.lock().unwrap();
        let top = std::env::temp_dir().join(format!("nn-made-or-{}", std::process::id()));
        let (build, state) = (top.join("b"), top.join("s"));
        std::fs::create_dir_all(build.join("inc")).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        let header = build.join("inc/n.h");
        std::fs::write(&header, "1").unwrap();
        let st = stamp(&std::fs::metadata(&header).unwrap());
        let record = format!("/s/a.drv\t9\t7\t8\tab\t0\tinc\n\t{st}\tinc/n.h\n");
        std::fs::write(state.join(RECORD), record).unwrap();
        read(&state, &build, true);
        assert_eq!(made_or_written("inc/n.h"), Some(7));
        std::fs::write(&header, "22").unwrap();
        assert_eq!(made_or_written("inc/n.h"), written(Path::new("inc/n.h")));
        assert!(made_or_written("inc/n.h") > Some(9));
        assert_eq!(made_or_written("inc/none.h"), None);
        *BEFORE.lock().unwrap() = None;
        std::fs::remove_dir_all(&top).unwrap();
    }

    /// Only files in the output itself go: not one that a link leads to, not
    /// one that a damaged record names outside it, and none that this run placed.
    #[test]
    fn what_a_link_leads_to_stays() {
        let top = std::env::temp_dir().join(format!("nn-make-way-{}", std::process::id()));
        let build = top.join("build");
        std::fs::create_dir_all(build.join("out/sub")).unwrap();
        std::fs::create_dir_all(top.join("mine")).unwrap();
        std::os::unix::fs::symlink(top.join("mine"), build.join("out/link")).unwrap();
        let named = ["out/a", "out/sub/b", "out/link/c", "out/../../mine/d", "e"];
        for f in named {
            std::fs::write(build.join(f), "").unwrap();
        }
        let gone = ["out/a", "out/sub/b"];
        let files = named.iter().chain(&["out/no/f"]).map(Path::new);
        remove_below(&build, Path::new("out"), files.clone(), 0).unwrap();
        assert!(named.iter().all(|f| build.join(f).exists()));
        remove_below(&build, Path::new("out"), files, i64::MAX).unwrap();
        for f in named {
            assert_eq!(build.join(f).exists(), !gone.contains(&f), "{f}");
        }
        std::fs::remove_dir_all(&top).unwrap();
    }
}
