//! The upload stamps an earlier run left, read a line at a time as they are
//! asked about.
//!
//! A driver on the compiler route lives for one translation unit and shares
//! one stamp file with every other of the build. Parsing it whole and asking
//! the disk about each store path in it, for the few files one unit reads,
//! made each compile cost what the whole build had uploaded so far.

use super::{BuilderRpcClient, HashMap, Stamp};
use harmonia_store_path::{StoreDir, StorePath};
use std::fmt::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[derive(Default)]
pub(super) struct Earlier {
    store_dir: Option<StoreDir>,
    body: &'static [u8],
    /// The files that were looked for in `body` itself.
    searched: Vec<Vec<u8>>,
    lines: Option<Lines>,
}

/// The stamps by their files, which is worth making for more than a few.
struct Lines {
    /// A file, and its size, time, store path and note as they were written.
    of: HashMap<&'static [u8], &'static [u8]>,
    /// Lines of the file that a later one replaced.
    replaced: usize,
}

/// How many files are looked for in the text before its lines are sorted out.
/// A compile of a few files is over sooner without, in a file that holds a
/// line for every source of the build.
const SEARCHED: usize = 8;

impl Earlier {
    /// What the last line for `key` says of it, once.
    fn take(&mut self, key: &[u8]) -> Option<&'static [u8]> {
        let body = self.body;
        if self.searched.iter().any(|k| k == key) {
            return None;
        }
        if self.lines.is_none() && self.searched.len() < SEARCHED {
            self.searched.push(key.to_vec());
            return last_line(body, key);
        }
        (self.lines.get_or_insert_with(|| Lines::of(body)).of).remove(key)
    }
}

fn last_line(body: &'static [u8], key: &[u8]) -> Option<&'static [u8]> {
    let start = [b"\n", key, b"\t"].concat();
    let from = memchr::memmem::find_iter(body, &start).last()? + start.len();
    // A line without its end is still being written.
    let (rest, before) = (&body[from..], &body[..from - start.len()]);
    match memchr::memchr(b'\n', rest) {
        Some(end) => Some(&rest[..end]),
        None => last_line(before, key),
    }
}

impl Lines {
    fn of(body: &'static [u8]) -> Self {
        let ends = || memchr::memchr_iter(b'\n', body);
        let mut of = HashMap::with_capacity_and_hasher(ends().count(), Default::default());
        let (mut from, mut given) = (0, 0);
        for end in ends() {
            let line = &body[from..end];
            from = end + 1;
            if let Some(tab) = memchr::memchr(b'\t', line) {
                given += 1;
                of.insert(&line[..tab], &line[tab + 1..]);
            }
        }
        let replaced = given - of.len();
        Lines { of, replaced }
    }
}

/// What a run adds to the file for the runs after it.
pub struct NewStamps {
    pub lines: String,
    /// The lines are all there is to say: the file held more of what no
    /// longer stands than of what does.
    pub whole: bool,
}

impl BuilderRpcClient {
    /// Gives the client the file earlier runs saved (`nar_stamps_to_save`),
    /// its first line with it, of which the last line for a file counts. One
    /// is believed only where the file still has its size and time and the
    /// store path is still there.
    pub fn seed_nar_stamps(&self, store_dir: &StoreDir, body: Vec<u8>) {
        *self.earlier.lock().unwrap() = Earlier {
            store_dir: Some(store_dir.clone()),
            // Kept for the life of the process, which asks for it once.
            body: Box::leak(body.into_boxed_slice()),
            ..Default::default()
        };
    }

    /// Takes over what an earlier run knew of `key`, if it still holds.
    pub(super) fn adopt_earlier(&self, key: &Path, stamp: impl FnOnce() -> Option<(u64, u128)>) {
        let earlier = &mut *self.earlier.lock().unwrap();
        if earlier.body.is_empty() {
            return;
        }
        let line = earlier.take(key.as_os_str().as_bytes());
        let (Some(line), Some(store_dir)) = (line, &earlier.store_dir) else {
            return;
        };
        let Some((size, mtime, sp, note)) = parsed(store_dir, line) else {
            return;
        };
        if stamp() != Some((size, mtime))
            || !(self.of_this_build || sp.to_absolute_path(store_dir).exists())
        {
            return;
        }
        let adopted = Stamp {
            note,
            saved: true,
            ..Stamp::new(size, mtime, sp)
        };
        let mut uploads = self.nar_uploads.lock().unwrap();
        uploads.entry(key.into()).or_insert(adopted);
    }

    /// Notes something of the upload of `key`, one word, which its stamp then
    /// carries (`nar_uploaded_as`).
    pub fn note_upload(&self, key: &Path, note: String) {
        if let Some(known) = (self.nar_uploads.lock().unwrap()).get_mut(key.as_os_str()) {
            known.saved &= known.note.as_ref() == Some(&note);
            known.note = Some(note);
        }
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
        let mut uploads = self.nar_uploads.lock().unwrap();
        let sent = || {
            uploads
                .values()
                .filter(|s| !unsent.files.contains_key(&s.path))
        };
        if sent().all(|s| s.saved) {
            return None;
        }
        let mut lines = earlier.lines.as_mut();
        let whole = (lines.as_ref()).is_some_and(|l| l.replaced > l.of.len() + uploads.len());
        let mut body = String::new();
        for (key, stamp) in uploads.iter_mut() {
            if unsent.files.contains_key(&stamp.path) || stamp.saved && !whole {
                continue;
            }
            stamp.saved = true;
            // A name the format cannot carry; no real path here is one.
            let Some(name) = key.to_str().filter(|k| !k.contains(['\t', '\n'])) else {
                continue;
            };
            if let Some(lines) = &mut lines {
                lines.of.remove(name.as_bytes());
            }
            let (size, mtime, path) = (stamp.size, stamp.mtime, store_dir.display(&stamp.path));
            let _ = write!(body, "{name}\t{size}\t{mtime}\t{path}");
            if let Some(note) = &stamp.note {
                let _ = write!(body, "\t{note}");
            }
            body.push('\n');
        }
        if body.is_empty() {
            return None;
        }
        if let Some(lines) = lines.filter(|_| whole) {
            for (key, line) in &lines.of {
                if let (Ok(key), Ok(line)) = (str::from_utf8(key), str::from_utf8(line)) {
                    let _ = writeln!(body, "{key}\t{line}");
                }
            }
            lines.replaced = 0;
        }
        Some(NewStamps { lines: body, whole })
    }
}

fn parsed(store_dir: &StoreDir, line: &[u8]) -> Option<(u64, u128, StorePath, Option<String>)> {
    let mut fields = str::from_utf8(line).ok()?.split('\t');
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
            let mut c = BuilderRpcClient::connect_unix(&d.join("no-daemon.sock"), true).unwrap();
            c.of_this_build = false;
            c.seed_nar_stamps(&store_dir, format!("first\n{body}").into_bytes());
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
        let noted = |client: &BuilderRpcClient, key: &std::path::Path| {
            let mut note = None;
            let now = std::time::Instant::now();
            let sp = client.nar_uploaded_as(key, super::super::file_stamp(key), now, |n| {
                note = n.map(str::to_string);
                true
            });
            (sp, note)
        };
        let second = client(body.clone());
        assert_eq!(
            noted(&second, &a),
            (Some(kept.clone()), Some("plain".into()))
        );
        assert_eq!(noted(&second, &other), (Some(kept.clone()), None));
        let now = std::time::Instant::now();
        let stamp = super::super::file_stamp(&a);
        assert_eq!(second.nar_uploaded_as(&a, stamp, now, |_| false), None);
        assert_eq!(second.nar_uploaded(&a), Some(kept.clone()));
        assert_eq!(second.nar_uploaded(&a), Some(kept.clone()));
        assert_eq!(second.nar_uploaded(&b), None);
        assert_eq!(second.nar_uploaded(&c), None);
        // The daemon of one build keeps what it was sent, and is not asked.
        let mut of_a_build = client(body.clone());
        of_a_build.of_this_build = true;
        assert_eq!(of_a_build.nar_uploaded(&b), Some(gone.clone()));
        assert_eq!(of_a_build.nar_uploaded(&c), None);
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
        // Looked for in the text, and once more were asked for, in its lines.
        let ask_for_more = |client: &BuilderRpcClient| {
            for n in 0..=super::SEARCHED {
                assert_eq!(client.nar_uploaded(&file(&format!("new{n}"))), None);
            }
            assert!(client.earlier.lock().unwrap().lines.is_some());
        };
        for more in [false, true] {
            let third = client(body.clone());
            if more {
                ask_for_more(&third);
            }
            assert_eq!(third.nar_uploaded(&other), Some(kept.clone()));
            assert_eq!(third.nar_uploaded(&c), Some(kept.clone()));
            assert_eq!(noted(&third, &other).1.as_deref(), Some("late"));
            assert!(third.nar_stamps_to_save(&store_dir).is_none());
            assert_eq!(third.earlier.lock().unwrap().lines.is_some(), more);
        }

        // Written anew once most of it is replaced, with what nobody asked for.
        let fourth = client(added.lines.repeat(4) + &body);
        ask_for_more(&fourth);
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
