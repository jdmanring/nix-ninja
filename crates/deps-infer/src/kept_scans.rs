//! What the drivers of one build read in the headers they scanned, kept for
//! those after them.
//!
//! On the compiler route each compile is a driver of its own, and each opened,
//! read and searched the same few hundred headers. The first one to scan a
//! header adds what it found to a file (`to_save`), and the others take it
//! from there (`seed`) while the header has its size and time: what an upload
//! stamp is believed by.
//!
//! The file is one record after another, each added in one write:
//!
//! - the length of the rest: u32
//! - the path: its length, u32, and its bytes
//! - a sum of what follows: u64
//! - the header's size and time: u64 and u128
//! - what was found
//!
//! A write that was cut short leaves the records after it out of step. Those
//! are not found, or their sum is wrong, and the header is read.

use crate::c_include_parser::{Directive, ScanResult};
use rustc_hash::{FxHashMap, FxHasher};
use std::hash::Hasher as _;
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;
use std::sync::Mutex;

/// A file's size and its time in nanoseconds since 1970.
type Key = (u64, u128);

struct Kept {
    /// The file as it was when this driver began.
    body: &'static [u8],
    /// The last record of each path, from its sum on.
    records: Option<FxHashMap<&'static [u8], &'static [u8]>>,
    /// How many headers were looked for so far.
    asked: usize,
    /// A file changed after this may change again within one tick of its time.
    settled: u128,
    new: Vec<u8>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// How many headers are read before the file is: a compile of a few is over
/// sooner without it. Going through 1 MiB of it takes as long as reading some
/// 16 headers, which come on top.
const READ: usize = 8;

impl Kept {
    /// Whether the header last looked for is read without looking in the file.
    fn is_early(&self) -> bool {
        self.asked <= READ + (self.body.len() >> 16)
    }
}

/// From here on scans are taken from `body` and kept for `to_save`. `now` is
/// the time, in nanoseconds since 1970.
pub fn seed(body: &'static [u8], now: u128) {
    /// Longer than a tick of the clock that files are stamped by.
    const TICKS: u128 = 100_000_000;
    *KEPT.lock().unwrap() = Some(Kept {
        body,
        records: None,
        asked: 0,
        settled: now.saturating_sub(TICKS),
        new: Vec::new(),
    });
}

/// The records to add to the file, once.
pub fn to_save() -> Option<Vec<u8>> {
    let mut kept = KEPT.lock().unwrap();
    let new = std::mem::take(&mut kept.as_mut()?.new);
    (!new.is_empty()).then_some(new)
}

/// What was found in the header at `path`, its real path, while it had `key`.
pub(crate) fn find(path: &Path, key: Key) -> Option<ScanResult> {
    let record = {
        let mut kept = KEPT.lock().unwrap();
        let kept = kept.as_mut()?;
        kept.asked += 1;
        if kept.body.is_empty() || kept.is_early() {
            return None;
        }
        let body = kept.body;
        let records = kept.records.get_or_insert_with(|| records(body));
        *records.get(path.as_os_str().as_bytes())?
    };
    let mut rest = Rest(record);
    let sum = u64::from_le_bytes(rest.take()?);
    if sum != sum_of(rest.0) {
        return None;
    }
    let of = (
        u64::from_le_bytes(rest.take()?),
        u128::from_le_bytes(rest.take()?),
    );
    if of != key {
        return None;
    }
    rest.scan()
}

/// Keeps what was `found` in the header at `path`, its real path.
pub(crate) fn keep(path: &Path, key: Key, found: &ScanResult) {
    let mut kept = KEPT.lock().unwrap();
    let Some(kept) = kept.as_mut().filter(|kept| key.1 < kept.settled) else {
        return;
    };
    // The file may have it. Added again by each compile, these made the file
    // longer for all the others.
    if !kept.body.is_empty() && kept.is_early() {
        return;
    }
    let new = &mut kept.new;
    let start = new.len();
    new.extend([0; 4]);
    text(new, path.as_os_str().as_bytes());
    let sum = new.len();
    new.extend([0; 8]);
    new.extend(key.0.to_le_bytes());
    new.extend(key.1.to_le_bytes());
    write(new, found);
    let of = sum_of(&new[sum + 8..]);
    new[sum..sum + 8].copy_from_slice(&of.to_le_bytes());
    let length = new.len() - start - 4;
    new[start..start + 4].copy_from_slice(&(length as u32).to_le_bytes());
}

fn records(body: &'static [u8]) -> FxHashMap<&'static [u8], &'static [u8]> {
    let mut of = FxHashMap::default();
    let mut rest = Rest(body);
    while let Some(record) = rest.bytes() {
        let mut record = Rest(record);
        if let Some(path) = record.bytes() {
            of.insert(path, record.0);
        }
    }
    of
}

fn sum_of(bytes: &[u8]) -> u64 {
    let mut sum = FxHasher::default();
    sum.write(bytes);
    // Zeros add nothing to it.
    sum.write_usize(bytes.len());
    sum.finish()
}

fn number(to: &mut Vec<u8>, n: usize) {
    to.extend((n as u32).to_le_bytes());
}

fn text(to: &mut Vec<u8>, bytes: &[u8]) {
    number(to, bytes.len());
    to.extend(bytes);
}

fn list<T>(to: &mut Vec<u8>, of: &[T], one: impl Fn(&mut Vec<u8>, &T)) {
    number(to, of.len());
    of.iter().for_each(|t| one(to, t));
}

/// All of it but what is told by the path or by the rest, which a header's
/// `assembler_files` is.
fn write(to: &mut Vec<u8>, found: &ScanResult) {
    fn name(to: &mut Vec<u8>, name: &String) {
        text(to, name.as_bytes());
    }
    let pair = |to: &mut Vec<u8>, (a, b): &(String, String)| {
        name(to, a);
        name(to, b);
    };
    let hash = |to: &mut Vec<u8>, hash: &u64| to.extend(hash.to_le_bytes());
    list(to, &found.directives, |to, d| {
        to.push(u8::from(d.quoted) | u8::from(d.next) << 1);
        text(to, d.name.as_os_str().as_bytes());
    });
    list(to, &found.arms, |to, (a, b, angled)| {
        to.push(u8::from(*angled));
        name(to, a);
        name(to, b);
    });
    list(to, &found.path_defines, pair);
    list(to, &found.macro_uses, name);
    list(to, &found.macro_aliases, pair);
    list(to, &found.live_uses, |to, (a, needed)| {
        name(to, a);
        list(to, needed, name);
    });
    list(to, &found.other_defines, hash);
    list(to, &found.all_defines, hash);
    list(to, &found.computed_unresolvable, name);
}

/// What is left to read of a record.
struct Rest(&'static [u8]);

impl Rest {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (taken, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*taken)
    }

    fn number(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take()?) as usize)
    }

    fn bytes(&mut self) -> Option<&'static [u8]> {
        let length = self.number()?;
        let (bytes, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(bytes)
    }

    fn name(&mut self) -> Option<String> {
        str::from_utf8(self.bytes()?).ok().map(str::to_string)
    }

    fn pair(&mut self) -> Option<(String, String)> {
        Some((self.name()?, self.name()?))
    }

    fn list<T>(&mut self, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..self.number()?).map(|_| one(self)).collect()
    }

    fn hashes(&mut self) -> Option<std::sync::Arc<[u64]>> {
        let length = self.number()?.checked_mul(8)?;
        let (bytes, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        let (each, _) = bytes.as_chunks();
        Some(each.iter().map(|b| u64::from_le_bytes(*b)).collect())
    }

    fn scan(&mut self) -> Option<ScanResult> {
        let directives = self.list(|rest| {
            let [flags] = rest.take()?;
            Some(Directive {
                quoted: flags & 1 != 0,
                next: flags & 2 != 0,
                name: rest.name()?.into(),
            })
        })?;
        let mut found = ScanResult::of(directives);
        found.arms = self.list(|rest| {
            let [angled] = rest.take()?;
            Some((rest.name()?, rest.name()?, angled != 0))
        })?;
        found.path_defines = self.list(Self::pair)?;
        found.macro_uses = self.list(Self::name)?;
        found.macro_aliases = self.list(Self::pair)?;
        found.live_uses = self.list(|rest| Some((rest.name()?, rest.list(Self::name)?)))?;
        found.other_defines = self.hashes()?;
        found.all_defines = self.hashes()?;
        found.computed_unresolvable = self.list(Self::name)?;
        self.0.is_empty().then_some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::c_include_parser::{meta_of, scan_directives};

    /// `KEPT` is one for the process.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    #[test]
    fn a_scan_takes_what_was_kept_and_keeps_what_it_finds() {
        let _one = ONE_AT_A_TIME.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("nn-kept-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(dir).unwrap();
        let header = |name: &str| {
            let path = dir.join(name);
            std::fs::write(&path, "#include <read.h>\n").unwrap();
            path
        };
        let known = header("known.h");
        let key = meta_of(&std::fs::metadata(&known).unwrap()).key().unwrap();
        let other = scan_directives(&header("other.h")).unwrap();
        seed(b"", 1 << 70);
        let mut kept = ScanResult::of(other.directives.clone());
        kept.directives[0].name = "kept.h".into();
        keep(&known, key, &kept);
        seed(to_save().unwrap().leak(), 1 << 70);
        let of = |path: &Path| scan_directives(path).unwrap().directives[0].name.clone();
        for n in 0..READ {
            assert_eq!(of(&header(&format!("{n}.h"))), Path::new("read.h"));
        }
        // The file was not looked in for these, which are not added to it.
        assert_eq!(to_save(), None);
        assert_eq!(of(&known), Path::new("kept.h"));
        // A source is read, and is not kept for others.
        let _ = to_save();
        assert_eq!(of(&header("a.c")), Path::new("read.h"));
        assert_eq!(to_save(), None);
        assert_eq!(of(&header("last.h")), Path::new("read.h"));
        assert!(to_save().is_some());
        *KEPT.lock().unwrap() = None;
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_header_is_read_as_it_was_found_until_it_changes() {
        let _one = ONE_AT_A_TIME.lock().unwrap();
        let text = "#include <a.h>\n#include \"b/../c.h\"\n#include_next <d.h>\n\
            #define P \"p.h\"\n#include P\n#define Q <q.h>\n#ifdef N\n#include M\n#endif\n\
            #define M L\n#include CAT(x, y)\n#define F(x) x\n";
        let dir = std::env::temp_dir().join(format!("nn-kept-scans-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let header = dir.join("h.h");
        std::fs::write(&header, text).unwrap();
        let found = scan_directives(&header).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!found.live_uses.is_empty() && !found.macro_aliases.is_empty());
        assert!(!found.computed_unresolvable.is_empty() && !found.arms.is_empty());

        let (path, key) = (Path::new("/s/h.h"), (7, 5));
        let look = |body: Vec<u8>, path: &Path, key: Key| {
            seed(body.leak(), 1 << 70);
            for _ in 0..READ {
                assert!(find(path, key).is_none());
            }
            find(path, key).map(|found| format!("{found:?}"))
        };
        let told = Some(format!("{found:?}"));

        // One that has just been changed is not kept.
        seed(b"", 100_000_005);
        keep(path, key, &found);
        assert_eq!(to_save(), None);
        seed(b"", 100_000_006);
        keep(path, key, &found);
        let one = to_save().unwrap();
        assert_eq!(to_save(), None);

        assert_eq!(look(one.clone(), path, key), told);
        assert_eq!(look(one.clone(), Path::new("/s/i.h"), key), None);
        for other in [(8, 5), (7, 6)] {
            assert_eq!(look(one.clone(), path, other), None);
        }
        // More are read first where the file is long.
        let long = [one.clone(), vec![0; 1 << 16]].concat();
        assert_eq!(look(long.clone(), path, key), None);
        assert_eq!(find(path, key).map(|f| format!("{f:?}")), told);
        // The last record counts.
        seed(b"", 1 << 70);
        keep(path, (9, 9), &ScanResult::of(Vec::new()));
        let two = [one.clone(), to_save().unwrap()].concat();
        assert_eq!(look(two, path, key), None);
        // Cut short anywhere, with another after it or none, it says nothing.
        for cut in 0..one.len() {
            assert_eq!(look(one[..cut].to_vec(), path, key), None);
            let after = [&one[..cut], &one].concat();
            assert!([None, told.clone()].contains(&look(after, path, key)));
        }
        *KEPT.lock().unwrap() = None;
    }
}
