//! `real_path`: where a path leads, asked of the disk once for a directory
//! that stands (`outside_stands`).

use crate::c_include_parser::{holds_dotdot, spelled_outside, standing, standing_for};
use crate::last_name::under;
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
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
}

static KNOWN: LazyLock<WhileStanding<Known>> = LazyLock::new(Default::default);

/// `std::fs::canonicalize`, which asks of each name in a path whether it is a
/// link. The working directory's own path has none, and a directory that
/// stands is asked about once.
pub fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    match resolve(path) {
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
/// asking of each name what it links to.
fn resolve(path: &Path) -> Option<std::io::Result<PathBuf>> {
    use std::io::ErrorKind;
    /// As many as the kernel follows.
    const LINKS: usize = 40;
    let period = standing();
    let cwd = working_dir(period)?;
    let mut asked: Vec<PathBuf> = Vec::new();
    let mut at = cwd.to_path_buf();
    // What is left of the path, from `at` on.
    let mut left = Cow::Borrowed(path);
    for _ in 0..=LINKS {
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
        if left.is_absolute() {
            match left.parent().filter(|p| known(p) && !holds_dotdot(&left)) {
                Some(dir) => {
                    at = dir.to_path_buf();
                    parts = Path::new(left.file_name()?).components();
                }
                None => at = PathBuf::from("/"),
            }
        }
        let mut is_dir = true;
        let mut link = None;
        for part in parts.by_ref() {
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
            keep_real(asked, &at);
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

/// Keeps the directories on the way to `at`, of the names that were `asked`
/// about and are no links.
fn keep_real(mut asked: Vec<PathBuf>, at: &Path) {
    // Those a further name was found in are directories.
    asked.retain(|p| p != at && at.starts_with(p));
    if let Some(deepest) = asked.last() {
        if let Some(period) = spelled_outside(deepest) {
            let asked = asked.into_iter().map(OsString::from);
            KNOWN.keep(period, |known| known.real.extend(asked));
        }
    }
}
