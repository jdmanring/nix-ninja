//! `real_path`: where a path leads, asked of the disk once for a directory
//! that stands (`outside_stands`).

use crate::c_include_parser::{holds_dotdot, spelled_outside, standing};
use rustc_hash::FxHashSet;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, RwLock, RwLockWriteGuard};

#[derive(Default)]
struct Kept {
    period: u64,
    /// Directories whose path, as it is here, goes through no link.
    real: FxHashSet<OsString>,
}

static KEPT: LazyLock<RwLock<Kept>> = LazyLock::new(Default::default);

/// What is kept, to be added to, if `period` still runs.
fn keep(period: u64) -> Option<RwLockWriteGuard<'static, Kept>> {
    let mut kept = KEPT.write().unwrap();
    if standing() != Some(period) {
        return None;
    }
    if kept.period != period {
        *kept = Kept {
            period,
            ..Default::default()
        };
    }
    Some(kept)
}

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

/// The real path of one that goes through no link; None where it does, where
/// it is not there, or where that takes more than asking about each name.
fn without_links(path: &Path) -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    let period = standing();
    let mut asked: Vec<PathBuf> = Vec::new();
    let mut at = cwd.clone();
    let mut is_dir = true;
    {
        let kept = KEPT.read().unwrap();
        let known = |p: &Path| {
            cwd.starts_with(p) || (period == Some(kept.period) && kept.real.contains(p.as_os_str()))
        };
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
        if let Some(mut kept) = spelled_outside(deepest).and_then(keep) {
            kept.real.extend(asked.into_iter().map(OsString::from));
        }
    }
    Some(at)
}
