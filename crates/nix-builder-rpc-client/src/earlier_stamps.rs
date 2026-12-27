//! The upload stamps an earlier run left, read a line at a time as they are
//! asked about.
//!
//! A driver on the compiler route lives for one translation unit and shares
//! one stamp file with every other of the build. Parsing it whole and asking
//! the disk about each store path in it, for the few files one unit reads,
//! made each compile cost what the whole build had uploaded so far.

use super::{BuilderRpcClient, HashMap};
use harmonia_store_path::{StoreDir, StorePath};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Earlier {
    store_dir: Option<StoreDir>,
    /// A file, and its size, time, store path and note as they were written.
    lines: HashMap<&'static str, &'static str>,
    /// Lines of the file that a later one replaced.
    replaced: usize,
    /// Of this run's uploads, what the file says already: taken over from it,
    /// or added to it.
    saved: HashMap<PathBuf, Said>,
    /// What the caller has to remember of an upload beside where it went.
    notes: HashMap<PathBuf, String>,
}

/// A file's size and time, and the note.
type Said = (u64, u128, Option<String>);

/// What a run adds to the file for the runs after it.
pub struct NewStamps {
    pub lines: String,
    /// The lines are all there is to say: the file held more of what no
    /// longer stands than of what does.
    pub whole: bool,
}

impl BuilderRpcClient {
    /// Gives the client the lines earlier runs saved (`nar_stamps_to_save`),
    /// of which the last for a file counts. One is believed only where the
    /// file still has its size and time and the store path is still there.
    pub fn seed_nar_stamps(&self, store_dir: &StoreDir, body: String) {
        // Kept for the life of the process, which asks for it once.
        let body: &'static str = Box::leak(body.into_boxed_str());
        let mut given = 0;
        // A line without its end is still being written.
        let whole = body.split_inclusive('\n').filter_map(|l| {
            let line = l.strip_suffix('\n')?.split_once('\t')?;
            given += 1;
            Some(line)
        });
        let lines: HashMap<_, _> = whole.collect();
        *self.earlier.lock().unwrap() = Earlier {
            store_dir: Some(store_dir.clone()),
            replaced: given - lines.len(),
            lines,
            ..Default::default()
        };
    }

    /// Takes over what an earlier run knew of `key`, if it still holds.
    pub(super) fn adopt_earlier(&self, key: &Path, stamp: impl FnOnce() -> Option<(u64, u128)>) {
        let earlier = &mut *self.earlier.lock().unwrap();
        if earlier.lines.is_empty() {
            return;
        }
        let line = key.to_str().and_then(|key| earlier.lines.remove(key));
        let (Some(line), Some(store_dir)) = (line, &earlier.store_dir) else {
            return;
        };
        let Some((size, mtime, sp, note)) = parsed(store_dir, line) else {
            return;
        };
        if stamp() == Some((size, mtime)) && sp.to_absolute_path(store_dir).exists() {
            if let Some(note) = &note {
                earlier.notes.insert(key.into(), note.clone());
            }
            earlier.saved.insert(key.into(), (size, mtime, note));
            let mut uploads = self.nar_uploads.lock().unwrap();
            uploads.entry(key.into()).or_insert((size, mtime, sp));
        }
    }

    /// What was noted of the upload of `key`, whose metadata is `md`, by this
    /// run or by an earlier one whose stamp still holds.
    pub fn upload_note(&self, key: &Path, stamp: Option<(u64, u128)>) -> Option<String> {
        self.adopt_earlier(key, || stamp);
        self.earlier.lock().unwrap().notes.get(key).cloned()
    }

    /// Notes something of the upload of `key`, one word, for `upload_note`.
    pub fn note_upload(&self, key: &Path, note: String) {
        let mut earlier = self.earlier.lock().unwrap();
        earlier.notes.insert(key.into(), note);
    }

    /// What the file does not say yet, None where that is nothing. A file
    /// that was named and never sent is not in the store, and is left out.
    ///
    /// ADDED, not written anew: the drivers of a build share the file, and
    /// each that uploaded its one source file wrote all that had been
    /// uploaded so far, over what the others had written since it read it.
    pub fn nar_stamps_to_save(&self, store_dir: &StoreDir) -> Option<NewStamps> {
        let earlier = &mut *self.earlier.lock().unwrap();
        let unsent = self.unsent.read().unwrap();
        let uploads = self.nar_uploads.lock().unwrap();
        let sent = uploads
            .iter()
            .filter(|(_, (.., sp))| !unsent.files.contains_key(sp));
        let whole = earlier.replaced > earlier.lines.len() + earlier.saved.len();
        let mut new = false;
        let mut body = String::new();
        for (key, (size, mtime, sp)) in sent {
            // A name the format cannot carry; no real path here is one.
            let Some(name) = key.to_str().filter(|k| !k.contains(['\t', '\n'])) else {
                continue;
            };
            earlier.lines.remove(name);
            let note = earlier.notes.get(key);
            let known = earlier
                .saved
                .get(key)
                .is_some_and(|(s, m, n)| (s, m) == (size, mtime) && n.as_ref() == note);
            new |= !known;
            if known && !whole {
                continue;
            }
            let _ = write!(body, "{name}\t{size}\t{mtime}\t{}", store_dir.display(sp));
            if let Some(note) = note {
                let _ = write!(body, "\t{note}");
            }
            body.push('\n');
            let said = (*size, *mtime, note.cloned());
            earlier.saved.insert(key.clone(), said);
        }
        if !new {
            return None;
        }
        if whole {
            for (key, line) in &earlier.lines {
                let _ = writeln!(body, "{key}\t{line}");
            }
            earlier.replaced = 0;
        }
        Some(NewStamps { lines: body, whole })
    }
}

fn parsed(store_dir: &StoreDir, line: &str) -> Option<(u64, u128, StorePath, Option<String>)> {
    let mut fields = line.split('\t');
    let size = fields.next()?.parse().ok()?;
    let mtime = fields.next()?.parse().ok()?;
    let sp = store_dir.parse(fields.next()?).ok()?;
    Some((size, mtime, sp, fields.next().map(str::to_string)))
}

#[cfg(test)]
mod tests {
    use super::super::{remember_nar_stamp, BuilderRpcClient, StorePath};
    use harmonia_store_path::StoreDir;

    #[test]
    fn a_line_is_believed_while_its_file_and_its_store_path_stand() {
        let d = std::env::temp_dir().join(format!("nn-earlier-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(d.join("store")).unwrap();
        let store_dir = StoreDir::new(d.join("store")).unwrap();
        let client = |body: String| {
            let c = BuilderRpcClient::connect_unix(&d.join("no-daemon.sock"), true).unwrap();
            c.seed_nar_stamps(&store_dir, body);
            c
        };
        let store_path = |c: char, there: bool| -> StorePath {
            let p = d.join(format!("store/{}-x", c.to_string().repeat(32)));
            if there {
                std::fs::write(&p, "x").unwrap();
            }
            store_dir.parse(p.to_str().unwrap()).unwrap()
        };
        let (kept, gone) = (store_path('0', true), store_path('1', false));
        let file = |name: &str| {
            std::fs::write(d.join(name), name).unwrap();
            d.join(name)
        };
        let (a, b, c, other) = (file("a"), file("b"), file("c"), file("other"));

        // A first run saves what it uploaded, and only what the store has.
        let first = client(String::new());
        assert!(first.nar_stamps_to_save(&store_dir).is_none());
        for (key, sp) in [(&a, &kept), (&b, &gone), (&c, &kept), (&other, &kept)] {
            let stamp = super::super::file_stamp(key);
            remember_nar_stamp(&first.nar_uploads, key, stamp, sp);
        }
        first.note_upload(&a, "plain".into());
        let new = first.nar_stamps_to_save(&store_dir).expect("four files");
        assert!(first.nar_stamps_to_save(&store_dir).is_none(), "said once");
        let body = new.lines;
        assert!(!new.whole && body.lines().count() == 4, "{body}");

        // The next believes `a`, not `b` whose store path went, nor `c` which
        // has changed.
        std::fs::write(&c, "longer than it was").unwrap();
        let md = |key: &std::path::Path| std::fs::metadata(key).unwrap();
        let second = client(body.clone());
        assert_eq!(
            second
                .upload_note(&a, super::super::stamp_of(&md(&a)))
                .as_deref(),
            Some("plain")
        );
        assert_eq!(
            second.upload_note(&other, super::super::stamp_of(&md(&other))),
            None
        );
        assert_eq!(second.nar_uploaded(&a), Some(kept.clone()));
        assert_eq!(second.nar_uploaded(&a), Some(kept.clone()));
        assert_eq!(second.nar_uploaded(&b), None);
        assert_eq!(second.nar_uploaded(&c), None);
        assert!(
            second.nar_stamps_to_save(&store_dir).is_none(),
            "nothing new"
        );

        // It adds an upload of its own, and a note it made, and no more.
        let stamp = super::super::file_stamp(&c);
        remember_nar_stamp(&second.nar_uploads, &c, stamp, &kept);
        second.note_upload(&other, "late".into());
        let added = second.nar_stamps_to_save(&store_dir).expect("a new one");
        let names = |body: &str| {
            let name = |l: &str| {
                l.split_once('\t')
                    .unwrap()
                    .0
                    .rsplit_once('/')
                    .unwrap()
                    .1
                    .into()
            };
            let mut names: Vec<String> = body.lines().map(name).collect();
            names.sort_unstable();
            names
        };
        assert!(!added.whole);
        assert_eq!(names(&added.lines), ["c", "other"]);

        // The last line for a file counts, and one half written does not.
        let half = added.lines.lines().next().unwrap();
        let body = format!("{body}{}{half}", added.lines);
        let third = client(body.clone());
        assert_eq!(third.nar_uploaded(&other), Some(kept.clone()));
        assert_eq!(third.nar_uploaded(&c), Some(kept.clone()));
        assert_eq!(
            third
                .upload_note(&other, super::super::stamp_of(&md(&other)))
                .as_deref(),
            Some("late")
        );
        assert!(third.nar_stamps_to_save(&store_dir).is_none());

        // Written anew once most of it is replaced, with what nobody asked for.
        let fourth = client(added.lines.repeat(4) + &body);
        std::fs::write(&c, "longer still than it was").unwrap();
        let stamp = super::super::file_stamp(&c);
        remember_nar_stamp(&fourth.nar_uploads, &c, stamp, &kept);
        let new = fourth.nar_stamps_to_save(&store_dir).expect("a new one");
        assert!(new.whole);
        assert_eq!(names(&new.lines), ["a", "b", "c", "other"]);

        // One held back is not in the store, so its stamp stays here.
        let held = client(String::new());
        let named = held
            .add_to_store_nar_cached("a", &a, &a, &std::fs::metadata(&a).unwrap(), None)
            .expect("named without a daemon");
        assert_eq!(held.nar_uploaded(&a), Some(named));
        assert!(held.nar_stamps_to_save(&store_dir).is_none());
        std::fs::remove_dir_all(&d).ok();
    }
}
