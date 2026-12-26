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
use std::path::Path;

#[derive(Default)]
pub(super) struct Earlier {
    store_dir: Option<StoreDir>,
    /// A file, and its size, time and store path as they were written.
    lines: HashMap<&'static str, &'static str>,
    /// How many of them this run has taken over.
    adopted: usize,
}

impl BuilderRpcClient {
    /// Gives the client the lines an earlier run saved
    /// (`nar_stamps_to_save`). One is believed only where the file still has
    /// its size and time and the store path is still there.
    pub fn seed_nar_stamps(&self, store_dir: &StoreDir, body: String) {
        // Kept for the life of the process, which asks for it once.
        let body: &'static str = Box::leak(body.into_boxed_str());
        *self.earlier.lock().unwrap() = Earlier {
            store_dir: Some(store_dir.clone()),
            lines: body.lines().filter_map(|l| l.split_once('\t')).collect(),
            adopted: 0,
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
        let Some((size, mtime, sp)) = parsed(store_dir, line) else {
            return;
        };
        if stamp() == Some((size, mtime)) && sp.to_absolute_path(store_dir).exists() {
            earlier.adopted += 1;
            let mut uploads = self.nar_uploads.lock().unwrap();
            uploads.entry(key.into()).or_insert((size, mtime, sp));
        }
    }

    /// The lines for the next run, None where this one has nothing to add. A
    /// file that was named and never sent is not in the store, and is left out.
    pub fn nar_stamps_to_save(&self, store_dir: &StoreDir) -> Option<String> {
        let earlier = self.earlier.lock().unwrap();
        let unsent = self.unsent.read().unwrap();
        let uploads = self.nar_uploads.lock().unwrap();
        let sent = uploads
            .iter()
            .filter(|(_, (.., sp))| !unsent.files.contains_key(sp));
        let mut body = String::new();
        let mut count = 0;
        for (key, (size, mtime, sp)) in sent {
            count += 1;
            // A name the format cannot carry; no real path here is one.
            let Some(key) = key.to_str().filter(|k| !k.contains(['\t', '\n'])) else {
                continue;
            };
            let _ = writeln!(body, "{key}\t{size}\t{mtime}\t{}", store_dir.display(sp));
        }
        if count <= earlier.adopted {
            return None;
        }
        for (key, line) in &earlier.lines {
            let _ = writeln!(body, "{key}\t{line}");
        }
        Some(body)
    }
}

fn parsed(store_dir: &StoreDir, line: &str) -> Option<(u64, u128, StorePath)> {
    let mut fields = line.split('\t');
    let size = fields.next()?.parse().ok()?;
    let mtime = fields.next()?.parse().ok()?;
    Some((size, mtime, store_dir.parse(fields.next()?).ok()?))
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
        assert_eq!(first.nar_stamps_to_save(&store_dir), None);
        for (key, sp) in [(&a, &kept), (&b, &gone), (&c, &kept), (&other, &kept)] {
            let stamp = super::super::file_stamp(key);
            remember_nar_stamp(&first.nar_uploads, key, stamp, sp);
        }
        let body = first.nar_stamps_to_save(&store_dir).expect("four files");
        assert_eq!(body.lines().count(), 4, "{body}");

        // The next believes `a`, not `b` whose store path went, nor `c` which
        // has changed.
        std::fs::write(&c, "longer than it was").unwrap();
        let second = client(body);
        assert_eq!(second.nar_uploaded(&a), Some(kept.clone()));
        assert_eq!(second.nar_uploaded(&a), Some(kept.clone()));
        assert_eq!(second.nar_uploaded(&b), None);
        assert_eq!(second.nar_uploaded(&c), None);
        assert_eq!(second.nar_stamps_to_save(&store_dir), None, "nothing new");

        // An upload of its own makes it write, with the line nobody asked for.
        let stamp = super::super::file_stamp(&c);
        remember_nar_stamp(&second.nar_uploads, &c, stamp, &kept);
        let body = second.nar_stamps_to_save(&store_dir).expect("a new one");
        let mut names: Vec<_> = body
            .lines()
            .map(|l| l.split_once('\t').unwrap().0.rsplit_once('/').unwrap().1)
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["a", "c", "other"]);
        let third = client(body);
        assert_eq!(third.nar_uploaded(&other), Some(kept.clone()));
        assert_eq!(third.nar_uploaded(&c), Some(kept));

        // One held back is not in the store, so its stamp stays here.
        let held = client(String::new());
        let named = held
            .add_to_store_nar_cached("a", &a, &a, &std::fs::metadata(&a).unwrap(), None)
            .expect("named without a daemon");
        assert_eq!(held.nar_uploaded(&a), Some(named));
        assert_eq!(held.nar_stamps_to_save(&store_dir), None);
        std::fs::remove_dir_all(&d).ok();
    }
}
