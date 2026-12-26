//! What a reader took from a file, kept while the file stands.
//!
//! Hundreds of steps of one build name the same includes, scripts and schemas,
//! and each step's closure is walked from its own sources.

use super::read_text;
use std::{
    ffi::OsString,
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, LazyLock, RwLock,
    },
};

type Kept<T> = rustc_hash::FxHashMap<OsString, (u64, u128, Arc<T>)>;

/// One reader's answers by the file's path as spelled, each good for as long as
/// the file's size and modification time are what they were.
pub(super) struct FileMemo<T>(LazyLock<RwLock<Kept<T>>>);

impl<T> FileMemo<T> {
    pub(super) const fn new() -> Self {
        Self(LazyLock::new(Default::default))
    }

    /// What `parse` makes of the text of `path`. A file that cannot be read is
    /// asked for again the next time.
    pub(super) fn get(
        &self,
        path: impl AsRef<Path>,
        parse: impl FnOnce(String) -> T,
    ) -> std::io::Result<Arc<T>> {
        let path = path.as_ref();
        // Before the read: a write in between leaves the new text under the
        // old key, which the next question does not match.
        let key = deps_infer::c_include_parser::file_key(path);
        if let Some((len, mtime)) = key {
            if let Some((l, m, found)) = self.0.read().unwrap().get(path.as_os_str()) {
                if (*l, *m) == (len, mtime) {
                    return Ok(found.clone());
                }
            }
        }
        let found = Arc::new(parse(read_text(path)?));
        if let Some((len, mtime)) = key {
            let kept = (len, mtime, found.clone());
            self.0.write().unwrap().insert(path.into(), kept);
        }
        Ok(found)
    }
}

/// `read_text` for a file that several readers of one step, or the same reader
/// of many steps, look into with different questions.
pub(super) fn file_text(path: impl AsRef<Path>) -> std::io::Result<Arc<String>> {
    /// The most text kept. Past it everything is dropped and collected anew.
    const MOST: usize = 64 << 20;
    static TEXTS: FileMemo<String> = FileMemo::new();
    static HELD: AtomicUsize = AtomicUsize::new(0);
    let mut read = 0;
    let text = TEXTS.get(path, |t| {
        read = t.len();
        t
    })?;
    if read > 0 && HELD.fetch_add(read, Ordering::Relaxed) + read > MOST {
        TEXTS.0.write().unwrap().clear();
        HELD.store(0, Ordering::Relaxed);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Scratch;
    use std::fs;

    #[test]
    fn a_file_is_parsed_once_until_it_changes() {
        static MEMO: FileMemo<usize> = FileMemo::new();
        let dir = Scratch::new(format!("nn-file-memo-{}", std::process::id()));
        let at = dir.join("f");
        let parsed = std::cell::Cell::new(0);
        let ask = || {
            MEMO.get(&at, |t| {
                parsed.set(parsed.get() + 1);
                t.len()
            })
        };
        assert!(ask().is_err(), "nothing is there yet");
        fs::write(&at, "one").unwrap();
        assert_eq!(*ask().unwrap(), 3);
        assert_eq!(*ask().unwrap(), 3);
        assert_eq!(parsed.get(), 1);
        fs::write(&at, "three").unwrap();
        assert_eq!(*ask().unwrap(), 5);
        assert_eq!(parsed.get(), 2);
        // The same size under another time.
        fs::write(&at, "seven").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        fs::File::open(&at).unwrap().set_modified(later).unwrap();
        ask().unwrap();
        assert_eq!(parsed.get(), 3);
        fs::remove_file(&at).unwrap();
        assert!(ask().is_err(), "a file that is gone has no text");
        assert_eq!(parsed.get(), 3);
    }

    #[test]
    fn a_binary_is_refused_every_time_and_a_text_is_as_read() {
        let dir = Scratch::new(format!("nn-file-text-{}", std::process::id()));
        let at = |n: &str| dir.join(n);
        fs::write(at("bin"), b"\xff\0").unwrap();
        fs::write(at("latin"), b"caf\xe9").unwrap();
        for _ in 0..2 {
            assert!(file_text(at("bin")).is_err());
            assert_eq!(*file_text(at("latin")).unwrap(), "caf\u{fffd}");
        }
    }
}
