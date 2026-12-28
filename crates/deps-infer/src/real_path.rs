//! `real_path`: where a path leads, asked of the disk once for a directory
//! that stands (`outside_stands`).

use crate::c_include_parser::{
    climbed, found_real, is_lexically_normal, is_plain, past_climb, same_text, spelled_outside,
    standing, standing_for,
};
use crate::last_name::under;
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, RwLock, RwLockReadGuard};

/// What was learned of files that stand, dropped when the period ends.
#[derive(Default)]
pub(crate) struct WhileStanding<T>(RwLock<(u64, T)>);

impl<T: Default> WhileStanding<T> {
    /// What is kept for `period`, if anything is.
    pub(crate) fn read(&self, period: Option<u64>) -> Option<RwLockReadGuard<'_, (u64, T)>> {
        let kept = self.0.read().unwrap();
        (Some(kept.0) == period).then_some(kept)
    }

    /// Adds to it, if `period` still runs.
    pub(crate) fn keep(&self, period: u64, add: impl FnOnce(&mut T)) {
        let mut kept = self.0.write().unwrap();
        if standing() != Some(period) {
            return;
        }
        if kept.0 != period {
            *kept = (period, T::default());
        }
        add(&mut kept.1);
    }
}

/// What is known of directories by their paths.
#[derive(Default)]
struct Known {
    /// The working directory, which no run leaves once it has begun.
    cwd: Option<Arc<Path>>,
    /// Those whose path, as it is here, goes through no link.
    real: FxHashSet<OsString>,
    /// What a path that goes through no link was answered with, and its real
    /// path with itself.
    answers: FxHashMap<OsString, PathBuf>,
}

static KNOWN: LazyLock<WhileStanding<Known>> = LazyLock::new(Default::default);

/// `std::fs::canonicalize`, which asks of each name in a path whether it is a
/// link. The working directory's own path has none, and a directory that
/// stands is asked about once.
pub fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    match resolve(path, false) {
        Some(answer) => answer,
        None => std::fs::canonicalize(path),
    }
}

/// `real_path` of a file that was just found to be there and no link itself.
pub(crate) fn real_path_of_no_link(path: &Path) -> std::io::Result<PathBuf> {
    match resolve(path, true) {
        Some(answer) => answer,
        None => std::fs::canonicalize(path),
    }
}

fn working_dir(period: Option<u64>) -> Option<Arc<Path>> {
    if let Some(cwd) = KNOWN.read(period).and_then(|k| k.1.cwd.clone()) {
        return Some(cwd);
    }
    let cwd: Arc<Path> = std::env::current_dir().ok()?.into();
    if let Some(period) = period {
        KNOWN.keep(period, |known| known.cwd = Some(cwd.clone()));
    }
    Some(cwd)
}

/// Whether a relative `spelled`, with nothing to remove from it but climbs it
/// begins with, goes to `real` from the working directory through no link.
/// Only answered while a period runs, which knows that directory.
pub fn is_spelled_real(spelled: &Path, real: &Path) -> bool {
    let Some(known) = KNOWN.read(standing()) else {
        return false;
    };
    let Some(mut dir) = known.1.cwd.as_deref() else {
        return false;
    };
    let mut below = spelled.as_os_str().as_encoded_bytes();
    while let Some(rest) = past_climb(below) {
        below = rest;
        match dir.parent() {
            Some(above) => dir = above,
            None => return false,
        }
    }
    let real = real.as_os_str().as_encoded_bytes();
    let dir = dir.as_os_str().as_encoded_bytes();
    let dir = dir.strip_suffix(b"/").unwrap_or(dir);
    let past = real.strip_prefix(dir).and_then(|r| r.strip_prefix(b"/"));
    past.is_some_and(|past| past == below)
}

/// Whether what `path` names is itself a link, None where nothing is there.
/// Asked once of a name in a directory that stands: a link there may lead to
/// a file that changes, but stays a link.
pub fn is_link(path: &Path) -> Option<bool> {
    static KNOWN: LazyLock<WhileStanding<FxHashMap<OsString, bool>>> =
        LazyLock::new(Default::default);
    if let Some(kept) = KNOWN.read(standing()) {
        if let Some(link) = kept.1.get(path.as_os_str()) {
            return Some(*link);
        }
    }
    let period = path.parent().and_then(standing_for);
    let link = std::fs::symlink_metadata(path).ok()?.is_symlink();
    if let Some(period) = period {
        KNOWN.keep(period, |known| {
            known.insert(path.into(), link);
        });
    }
    Some(link)
}

/// Whether `dir` is known to hold no link, as nearly every directory of a
/// source tree does. It is listed once it was asked about a few times, so that
/// a run of one compile does not list a directory of thousands for one header.
pub fn holds_no_link(dir: &Path) -> bool {
    /// How often it was asked about, or what was found.
    const ASKED: u32 = 8;
    const HOLDS: u32 = u32::MAX - 1;
    const NONE: u32 = u32::MAX;
    static KNOWN: LazyLock<WhileStanding<FxHashMap<OsString, AtomicU32>>> =
        LazyLock::new(Default::default);
    let Some(period) = standing() else {
        return false;
    };
    if let Some(kept) = KNOWN.read(Some(period)) {
        if let Some(known) = kept.1.get(dir.as_os_str()) {
            match known.load(Ordering::Relaxed) {
                NONE => return true,
                HOLDS => return false,
                0..ASKED => {
                    known.fetch_add(1, Ordering::Relaxed);
                    return false;
                }
                _ => {}
            }
            let is_link = |e: std::io::Result<std::fs::DirEntry>| -> std::io::Result<bool> {
                Ok(e?.file_type()?.is_symlink())
            };
            let none = std::fs::read_dir(dir)
                .is_ok_and(|mut files| !files.any(|e| is_link(e).unwrap_or(true)));
            known.store(if none { NONE } else { HOLDS }, Ordering::Relaxed);
            return none;
        }
    }
    let first = standing_for(dir).map_or(HOLDS, |_| 1);
    KNOWN.keep(period, |known| {
        known.insert(dir.into(), AtomicU32::new(first));
    });
    false
}

/// `real_path` of a directory that is there, asked once while a run lasts, as
/// `is_dir_kept` is. A step can put its own link in the place of a link, so
/// one below the build directory is asked about again where a link leads
/// there. Each is kept for good: a build names few.
pub fn real_dir_kept(dir: &Path) -> Option<Cow<'static, Path>> {
    static REAL: LazyLock<WhileStanding<FxHashMap<OsString, &'static Path>>> =
        LazyLock::new(Default::default);
    let period = standing();
    if let Some(real) = REAL
        .read(period)
        .and_then(|k| k.1.get(dir.as_os_str()).copied())
    {
        return Some(real.into());
    }
    let real = real_path(dir).ok()?;
    // The working directory and those above it are never links.
    let above =
        || (dir.components()).all(|c| matches!(c, Component::CurDir | Component::ParentDir));
    let no_link = || same_text(dir, &real) || is_spelled_real(dir, &real) || above();
    let Some(period) = period.filter(|p| no_link() || standing_for(dir) == Some(*p)) else {
        return Some(real.into());
    };
    let real: &'static Path = Box::leak(real.into_boxed_path());
    REAL.keep(period, |known| {
        known.insert(dir.into(), real);
    });
    Some(real.into())
}

/// Whether `path` is a directory. One that is there is asked about once while
/// a run lasts: nothing in a run takes one away that a later step names.
pub fn is_dir_kept(path: &Path) -> bool {
    static THERE: LazyLock<WhileStanding<FxHashSet<OsString>>> = LazyLock::new(Default::default);
    let period = standing();
    if (THERE.read(period)).is_some_and(|there| there.1.contains(path.as_os_str())) {
        return true;
    }
    let is_dir = path.is_dir();
    if let Some(period) = period.filter(|_| is_dir) {
        THERE.keep(period, |there| {
            there.insert(path.into());
        });
    }
    is_dir
}

/// Whether the last name of `path` has to be a directory. An empty path is
/// none.
fn asks_for_a_dir(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    bytes.is_empty() || bytes.ends_with(b"/") || bytes.ends_with(b"/.")
}

/// The real path, or that nothing is there; None where that takes more than
/// asking of each name what it links to. `no_link` says the last name is none.
fn resolve(path: &Path, no_link: bool) -> Option<std::io::Result<PathBuf>> {
    use std::io::ErrorKind;
    /// As many as the kernel follows.
    const LINKS: usize = 40;
    let period = standing();
    if !no_link {
        if let Some(real) = kept_answer(path, period) {
            return Some(Ok(real));
        }
    }
    let cwd = working_dir(period)?;
    // Climbs from a directory whose path has no link leave it by name.
    let (from, below) = climbed(&cwd, path);
    if no_link && is_plain(below) {
        let whole = from.join(below);
        if is_in_real_dir(&whole, &cwd, period) {
            return Some(Ok(whole));
        }
    }
    let mut asked: Vec<PathBuf> = Vec::new();
    let mut at = from.to_path_buf();
    // What is left of the path, from `at` on.
    let mut left = Cow::Borrowed(below);
    for followed in 0..=LINKS {
        if asks_for_a_dir(&left) {
            return None;
        }
        let kept = KNOWN.read(period);
        let real = |p: &Path| {
            kept.as_ref()
                .is_some_and(|k| k.1.real.contains(p.as_os_str()))
        };
        let known = |p: &Path| under(&cwd, p) || real(p);
        let mut parts = left.components();
        // The directory whole, before a name at a time.
        match known_dir(&at, &left, known) {
            Some((dir, name)) => (at, parts) = (dir, name.components()),
            None if left.is_absolute() => at = PathBuf::from("/"),
            None => {}
        }
        let mut is_dir = true;
        let mut link = None;
        while let Some(part) = parts.next() {
            match part {
                Component::RootDir | Component::CurDir => {}
                Component::ParentDir if is_dir => {
                    at.pop();
                }
                Component::Normal(name) => {
                    at.push(name);
                    is_dir = known(&at);
                    if is_dir {
                        continue;
                    }
                    if parts.as_path().as_os_str().is_empty() {
                        let known = |k: &RwLockReadGuard<(u64, Known)>| {
                            (k.1.answers.get(at.as_os_str())).is_some_and(|a| same_text(a, &at))
                        };
                        let found = || found_real(&at, period).is_some_and(|a| same_text(&a, &at));
                        if kept.as_ref().is_some_and(known) || (period.is_some() && found()) {
                            continue;
                        }
                        if no_link {
                            asked.push(at.clone());
                            continue;
                        }
                    }
                    match std::fs::read_link(&at) {
                        Ok(target) => {
                            link = Some(target);
                            break;
                        }
                        // It is there and no link.
                        Err(e) if e.kind() == ErrorKind::InvalidInput => asked.push(at.clone()),
                        Err(e) if e.kind() == ErrorKind::NotFound => return Some(Err(e)),
                        Err(_) => return None,
                    }
                }
                _ => return None,
            }
        }
        let Some(target) = link else {
            drop(kept);
            if let Some(period) = period {
                keep_real(period, asked, &at, (followed == 0).then_some(path));
            }
            return Some(Ok(at));
        };
        at.pop();
        let rest = parts.as_path();
        left = Cow::Owned(match rest.as_os_str().is_empty() {
            true => target,
            false => target.join(rest),
        });
    }
    None
}

/// What `path` was answered with in `period`, if that runs.
fn kept_answer(path: &Path, period: Option<u64>) -> Option<PathBuf> {
    period?;
    let answer = |k: RwLockReadGuard<(u64, Known)>| k.1.answers.get(path.as_os_str()).cloned();
    (KNOWN.read(period).and_then(answer)).or_else(|| found_real(path, period))
}

/// Whether the directory that holds `file`, a plain absolute path, is known
/// to be reached through no link.
fn is_in_real_dir(file: &Path, cwd: &Path, period: Option<u64>) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    let whole = file.as_os_str().as_bytes();
    let Some(slash) = whole.iter().rposition(|b| *b == b'/').filter(|s| *s > 0) else {
        return false;
    };
    let dir = OsStr::from_bytes(&whole[..slash]);
    under(cwd, Path::new(dir)) || KNOWN.read(period).is_some_and(|k| k.1.real.contains(dir))
}

/// The directory of `at.join(left)`, if it is `known`, and the name in it.
fn known_dir<'a>(
    at: &Path,
    left: &'a Path,
    known: impl Fn(&Path) -> bool,
) -> Option<(PathBuf, &'a Path)> {
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    if !is_lexically_normal(left) {
        return None;
    }
    let mut whole = at.join(left).into_os_string().into_vec();
    let slash = whole.iter().rposition(|b| *b == b'/').filter(|s| *s > 0)?;
    let named = whole.len() - slash - 1;
    whole.truncate(slash);
    let dir = PathBuf::from(OsString::from_vec(whole));
    let name = &left.as_os_str().as_bytes()[left.as_os_str().len() - named..];
    known(&dir).then(|| (dir, Path::new(OsStr::from_bytes(name))))
}

/// Keeps `at` and the directories on the way to it, of the names that were
/// `asked` about and are no links.
/// So is that `path` leads there, which went through none.
fn keep_real(period: u64, mut asked: Vec<PathBuf>, at: &Path, path: Option<&Path>) {
    asked.retain(|p| at.starts_with(p));
    // The others were known in this period, and are in no place that is
    // written to.
    if (asked.last()).is_some_and(|deepest| spelled_outside(deepest) != Some(period)) {
        return;
    }
    // Those a further name was found in are directories. The last may be one
    // too, and is only ever taken for itself.
    let file = asked.pop_if(|p| same_text(p, at)).map(OsString::from);
    let dirs = asked.into_iter().map(OsString::from);
    KNOWN.keep(period, |known| {
        if let Some(path) = path.filter(|path| !same_text(path, at)) {
            known.answers.insert(path.into(), at.into());
        }
        known.answers.extend(file.map(|file| (file, at.into())));
        known.real.extend(dirs);
    });
}
