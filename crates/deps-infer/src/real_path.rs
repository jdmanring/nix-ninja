//! `real_path`: where a path leads, asked of the disk once for a directory
//! that stands (`outside_stands`).

use crate::c_include_parser::{holds_dotdot, spelled_outside, standing, standing_for};
use crate::last_name::under;
use rustc_hash::{FxHashMap, FxHashSet};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, RwLock, RwLockReadGuard};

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

/// Directories whose path, as it is here, goes through no link.
static REAL: LazyLock<WhileStanding<FxHashSet<OsString>>> = LazyLock::new(Default::default);

/// `std::fs::canonicalize`, which asks of each name in a path whether it is a
/// link. The working directory's own path has none, and a directory that
/// stands is asked about once.
pub fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    let bytes = path.as_os_str().as_encoded_bytes();
    // The last name of these has to be a directory, and an empty path is none.
    if !(bytes.is_empty() || bytes.ends_with(b"/") || bytes.ends_with(b"/.")) {
        if let Some(real) = without_links(path) {
            return Ok(real);
        }
    }
    std::fs::canonicalize(path)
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

/// The real path of one that goes through no link; None where it does, where
/// it is not there, or where that takes more than asking about each name.
fn without_links(path: &Path) -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    let period = standing();
    let mut asked: Vec<PathBuf> = Vec::new();
    let mut at = cwd.clone();
    let mut is_dir = true;
    {
        let kept = REAL.read(period);
        let real = |p: &Path| kept.as_ref().is_some_and(|k| k.1.contains(p.as_os_str()));
        let known = |p: &Path| under(&cwd, p) || real(p);
        let mut parts = path.components();
        if path.is_absolute() {
            match path.parent().filter(|p| known(p) && !holds_dotdot(path)) {
                Some(dir) => {
                    at = dir.to_path_buf();
                    parts = Path::new(path.file_name()?).components();
                }
                None => at = PathBuf::from("/"),
            }
        }
        for part in parts {
            match part {
                Component::RootDir | Component::CurDir => {}
                Component::ParentDir if is_dir => {
                    at.pop();
                }
                Component::Normal(name) => {
                    at.push(name);
                    is_dir = known(&at);
                    if !is_dir {
                        // Not a link, which is the only answer wanted here.
                        let no_link = std::fs::read_link(&at).err()?;
                        if no_link.kind() != std::io::ErrorKind::InvalidInput {
                            return None;
                        }
                        asked.push(at.clone());
                    }
                }
                _ => return None,
            }
        }
    }
    // Those a further name was found in are directories.
    asked.retain(|p| *p != at && at.starts_with(p));
    if let Some(deepest) = asked.last() {
        if let Some(period) = spelled_outside(deepest) {
            let asked = asked.into_iter().map(OsString::from);
            REAL.keep(period, |real| real.extend(asked));
        }
    }
    Some(at)
}
