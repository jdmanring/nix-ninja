//! Which names an include directory does not hold, so that it need not be
//! asked for each: a search looks for a header in every directory of the
//! command until one has it, and nearly all of them lack it.

use crate::c_include_parser::{
    holds_dotdot, is_file_once, lexical_normalize, standing, standing_for,
};
use crate::real_path::WhileStanding;
use rustc_hash::{FxHashMap, FxHashSet};
use std::ffi::OsString;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::LazyLock;

enum Listed {
    /// How often the directory was asked for a name.
    Asked(AtomicU32),
    Holds(FxHashSet<OsString>),
    /// One that may change, cannot be read, or is spelled with a climb in it.
    Never,
}

static LISTED: LazyLock<WhileStanding<FxHashMap<OsString, Listed>>> =
    LazyLock::new(Default::default);

/// Whether the file `name` is below `dir`, for a caller with many names to
/// look for in the same few directories.
pub fn holds_file(dir: &Path, name: &str) -> bool {
    !lacks(dir, Path::new(name)) && is_file_once(&dir.join(name))
}

/// Whether `dir`, which stands, holds nothing that `tail` could begin with.
/// It is listed once it was asked for a few names, so that one asked for a
/// single name is not read whole.
pub fn lacks(dir: &Path, tail: &Path) -> bool {
    const ASKED: u32 = 16;
    let (Some(period), Some(Component::Normal(name))) = (standing(), tail.components().next())
    else {
        return false;
    };
    // A climb is also answered as it is spelled (`probe_disk`).
    if holds_dotdot(tail) {
        return false;
    }
    let keep = |listed: Listed| {
        LISTED.keep(period, |dirs| {
            dirs.insert(dir.into(), listed);
        })
    };
    let mut known = false;
    if let Some(kept) = LISTED.read(Some(period)) {
        match kept.1.get(dir.as_os_str()) {
            Some(Listed::Holds(names)) => return !names.contains(name),
            Some(Listed::Never) => return false,
            Some(Listed::Asked(n)) if n.fetch_add(1, Ordering::Relaxed) < ASKED => return false,
            Some(Listed::Asked(_)) => known = true,
            None => {}
        }
    }
    if !known {
        let stands = standing_for(dir).is_some() && lexical_normalize(dir) == dir;
        keep(match stands {
            true => Listed::Asked(AtomicU32::new(1)),
            false => Listed::Never,
        });
        return false;
    }
    let names: std::io::Result<FxHashSet<OsString>> = std::fs::read_dir(dir)
        .and_then(|entries| entries.map(|e| e.map(|e| e.file_name())).collect());
    let Ok(names) = names else {
        keep(Listed::Never);
        return false;
    };
    let lacks = !names.contains(name);
    keep(Listed::Holds(names));
    lacks
}
