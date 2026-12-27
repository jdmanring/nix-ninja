//! What a step's built inputs are once they are made, and what discovery finds
//! in them, kept for the steps that are given the same ones.

use crate::derived::DerivedFile;
use crate::subtool::dynamic_task::scan_inputs;
use crate::task::USED_HEADERS;
pub use crate::task::{
    discover_c_includes, DeferMiss, Discovered, EdgeView, ProducerIndex, Stands,
};
use anyhow::Result;
use deps_infer::c_include_parser::{Files, Names};
use nix_ninja_task::derived_file::header_like;
use rustc_hash::FxHashMap as HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The files a step is given by other steps, once those are made: where each
/// is, by its build path, with what `scan_inputs` does to both.
pub struct MadeInputs {
    pub paths: HashMap<PathBuf, PathBuf>,
    pub seeds: Vec<PathBuf>,
    /// How many are named as a header is.
    pub headers: u64,
    names: std::sync::OnceLock<Names>,
    answers: std::sync::Mutex<Vec<Answer>>,
}

/// What discovery found for a compile, for the next with the same flags: it
/// begins at the files both are given, and the unit is none of them. The
/// compiles of a target differ in their unit and in what they write.
struct Answer {
    flags: String,
    carried_trees: Vec<PathBuf>,
    /// The `ProducerIndex` it was looked for in, by address.
    producer: Option<usize>,
    found: Discovered,
}

/// The command without the unit and the files it writes, or None where one is
/// spelled so that it cannot be told where it ends.
pub fn shared_flags(cmdline: &str) -> Option<String> {
    let mut out = String::with_capacity(cmdline.len());
    let mut own = false;
    for word in cmdline.split(' ') {
        if own && (word.is_empty() || word.contains(['"', '\'', '\\'])) {
            return None;
        }
        if !own {
            out.push_str(word);
            out.push(' ');
        }
        own = !own && ["-c", "-o", "-MF", "-MT", "-MQ"].contains(&word);
    }
    Some(out)
}

impl From<HashMap<PathBuf, PathBuf>> for MadeInputs {
    fn from(mut paths: HashMap<PathBuf, PathBuf>) -> Self {
        let headers = paths.keys().filter(|p| header_like(p)).count() as u64;
        let seeds = scan_inputs(&mut paths);
        MadeInputs {
            paths,
            seeds,
            headers,
            names: Default::default(),
            answers: Default::default(),
        }
    }
}

/// Discovery and narrowing walk with the same files, of each compile that is
/// given them.
impl Files for MadeInputs {
    fn get(&self, path: &Path) -> Option<&Path> {
        Files::get(&self.paths, path)
    }

    fn entries<'a>(&'a self) -> Box<dyn Iterator<Item = (&'a Path, &'a Path)> + 'a> {
        self.paths.entries()
    }

    fn names(&self) -> Option<&Names> {
        Some(self.names.get_or_init(|| Names::of(&self.paths)))
    }
}

impl MadeInputs {
    /// Every one that is no directory is a seed.
    pub fn hold_a_tree(&self) -> bool {
        self.seeds.len() < self.paths.len()
    }

    /// `find`'s answer, or the one it gave for the same `flags` while that
    /// stands.
    pub fn answer(
        &self,
        flags: Option<String>,
        carried_trees: &[PathBuf],
        producer: Option<usize>,
        find: impl FnOnce() -> Result<(Discovered, Option<DeferMiss>)>,
    ) -> Result<(Discovered, Option<DeferMiss>)> {
        const KEPT: usize = 4;
        let Some(flags) = flags else { return find() };
        let same = |a: &Answer| {
            a.flags == flags && a.producer == producer && a.carried_trees == carried_trees
        };
        let known = self
            .answers
            .lock()
            .unwrap()
            .iter()
            .find(|a| same(a))
            .map(|a| a.found.clone());
        if let Some(found) = known.filter(|f| f.stands.as_ref().is_some_and(|s| s.holds())) {
            USED_HEADERS.fetch_add(found.used, std::sync::atomic::Ordering::Relaxed);
            return Ok((found, None));
        }
        let (found, defer) = find()?;
        if found.stands.is_some() {
            let mut answers = self.answers.lock().unwrap();
            answers.retain(|a| !same(a));
            answers.insert(
                0,
                Answer {
                    flags,
                    carried_trees: carried_trees.to_vec(),
                    producer,
                    found: found.clone(),
                },
            );
            answers.truncate(KEPT);
        }
        Ok((found, defer))
    }
}

/// `MadeInputs` for the last lists asked about: the compiles of a target are
/// given the same files, and each found them and hashed every path anew. Few,
/// since a list can hold thousands. The files keep their addresses while they
/// are in a list here, so nearly every comparison is of those.
#[derive(Default)]
pub struct LastMade(std::sync::Mutex<std::collections::VecDeque<MadeOf>>);

type MadeOf = (Vec<DerivedFile>, Arc<MadeInputs>);

impl LastMade {
    const KEPT: usize = 16;

    pub fn get(
        &self,
        files: Vec<DerivedFile>,
        make: impl FnOnce(&[DerivedFile]) -> Result<HashMap<PathBuf, PathBuf>>,
    ) -> Result<Arc<MadeInputs>> {
        let mut last = self.0.lock().unwrap();
        if let Some(at) = last.iter().position(|(of, _)| *of == files) {
            let found = last.remove(at).expect("a place in it");
            let made = found.1.clone();
            last.push_front(found);
            return Ok(made);
        }
        // Not held over a build.
        drop(last);
        let made = Arc::new(MadeInputs::from(make(&files)?));
        let mut last = self.0.lock().unwrap();
        last.push_front((files, made.clone()));
        last.truncate(Self::KEPT);
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harmonia_store_derivation::derived_path::SingleDerivedPath;
    use harmonia_store_path::StoreDir;

    /// A list asked about again is not built again, one that differs in a file
    /// is, and only the last of them are kept. A failure keeps nothing.
    #[test]
    fn the_last_lists_are_made_once() {
        let store_dir = StoreDir::new(Path::new("/nix/store")).unwrap();
        let file = |name: &str| {
            let path = "/nix/store/f6m77zjnky9zy1vsiwfz3d9886x4pn3b-x";
            let path = SingleDerivedPath::Opaque(store_dir.parse(path).unwrap());
            DerivedFile::new(path, name.into(), None)
        };
        let last = LastMade::default();
        let asked = std::cell::Cell::new(0);
        let ask = |names: &[&str]| {
            let files: Vec<_> = names.iter().map(|n| file(n)).collect();
            let made = last.get(files, |files| {
                asked.set(asked.get() + 1);
                let at = |f: &DerivedFile| (f.build_path.clone(), "/absent".into());
                Ok(files.iter().map(at).collect())
            });
            let made = made.unwrap();
            assert_eq!(made.paths.len(), names.len());
            assert!(names.iter().all(|n| made.paths.contains_key(Path::new(n))));
            (asked.get(), made.headers)
        };
        assert_eq!(ask(&["a.h", "b.c"]), (1, 1));
        assert_eq!(ask(&["a.h", "b.c"]), (1, 1));
        assert_eq!(ask(&["a.h"]), (2, 1));
        assert_eq!(ask(&["a.h", "c.h"]), (3, 2));
        for n in 0..LastMade::KEPT - 1 {
            ask(&[&format!("{n}.h")]);
        }
        let so_far = asked.get();
        assert_eq!(ask(&["a.h", "c.h"]).0, so_far);
        assert_eq!(ask(&["a.h"]).0, so_far + 1);

        let last = LastMade::default();
        let fails = |_: &[DerivedFile]| Err(anyhow::anyhow!("not built"));
        assert!(last.get(vec![file("a.h")], fails).is_err());
        assert!(last
            .get(vec![file("a.h")], |_| Ok(HashMap::default()))
            .is_ok());
    }
}
