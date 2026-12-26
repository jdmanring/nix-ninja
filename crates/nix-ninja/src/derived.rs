//! The driver's handle on a file a step reads or writes.
//!
//! One file is an input of thousands of steps, and the driver holds it in its
//! map, in each step's input list and in the lists on the way there. A clone
//! is a count here, where the record itself is a path and a store name to
//! copy. Changing one through the handle copies the record first if another
//! holder has it, so a clone is still a value of its own.

use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::StoreDir;
use nix_ninja_task::derived_file::DerivedFile as Record;
use rustc_hash::FxHasher;
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

#[derive(Clone)]
pub struct DerivedFile(Arc<Kept>);

/// The record, and the hash of its build path once a set has asked for it:
/// every step that reads the file asks again.
struct Kept {
    record: Record,
    path_hash: OnceLock<u64>,
}

impl Clone for Kept {
    /// For a holder about to change it, so without the hash.
    fn clone(&self) -> Self {
        self.record.clone().into()
    }
}

impl From<Record> for Kept {
    fn from(record: Record) -> Self {
        Kept {
            record,
            path_hash: OnceLock::new(),
        }
    }
}

impl DerivedFile {
    fn path_hash(&self) -> u64 {
        *self.0.path_hash.get_or_init(|| {
            let mut fx = FxHasher::default();
            self.build_path.hash(&mut fx);
            fx.finish()
        })
    }
}

impl PartialEq for DerivedFile {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || **self == **other
    }
}

impl Eq for DerivedFile {}

impl PartialOrd for DerivedFile {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DerivedFile {
    fn cmp(&self, other: &Self) -> Ordering {
        if Arc::ptr_eq(&self.0, &other.0) {
            return Ordering::Equal;
        }
        (**self).cmp(&**other)
    }
}

impl DerivedFile {
    pub fn new(
        derived_path: SingleDerivedPath,
        build_path: PathBuf,
        rel_path: Option<PathBuf>,
    ) -> Self {
        Record {
            derived_path,
            build_path,
            rel_path,
        }
        .into()
    }

    pub fn from_encoded(store_dir: &StoreDir, encoded: &str) -> anyhow::Result<Self> {
        Record::from_encoded(store_dir, encoded).map(Into::into)
    }
}

impl From<Record> for DerivedFile {
    fn from(record: Record) -> Self {
        DerivedFile(Arc::new(record.into()))
    }
}

impl Deref for DerivedFile {
    type Target = Record;
    fn deref(&self) -> &Record {
        &self.0.record
    }
}

impl DerefMut for DerivedFile {
    fn deref_mut(&mut self) -> &mut Record {
        let kept = Arc::make_mut(&mut self.0);
        kept.path_hash = OnceLock::new();
        &mut kept.record
    }
}

/// A step's inputs, one for each build path. The path is the record's own, so
/// the set holds no second copy of it.
#[derive(Default)]
pub struct InputSet(HashSet<ByPath, BuildHasherDefault<PathHasher>>);

/// Fx, which can be handed what it answered before.
#[derive(Default)]
struct PathHasher {
    fx: FxHasher,
    known: Option<u64>,
}

impl Hasher for PathHasher {
    fn finish(&self) -> u64 {
        self.known.unwrap_or_else(|| self.fx.finish())
    }

    fn write(&mut self, bytes: &[u8]) {
        self.fx.write(bytes);
    }

    fn write_u8(&mut self, n: u8) {
        self.fx.write_u8(n);
    }

    fn write_u32(&mut self, n: u32) {
        self.fx.write_u32(n);
    }

    fn write_usize(&mut self, n: usize) {
        self.fx.write_usize(n);
    }

    /// A finished hash. No path's hash writes one of these.
    fn write_u128(&mut self, n: u128) {
        self.known = Some(n as u64);
    }
}

struct ByPath(DerivedFile);

impl Borrow<Path> for ByPath {
    fn borrow(&self) -> &Path {
        &self.0.build_path
    }
}

impl Hash for ByPath {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u128(self.0.path_hash().into());
    }
}

impl PartialEq for ByPath {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.0.build_path, &other.0.build_path);
        a.as_os_str() == b.as_os_str() || a == b
    }
}

impl Eq for ByPath {}

impl InputSet {
    /// Adds `file`, in the place of one with its build path.
    pub fn put(&mut self, file: DerivedFile) {
        self.0.replace(ByPath(file));
    }

    /// Adds `file` unless one with its build path is there.
    pub fn put_if_absent(&mut self, file: &DerivedFile) {
        self.0.insert(ByPath(file.clone()));
    }

    pub fn get(&self, build_path: &Path) -> Option<&DerivedFile> {
        self.0.get(build_path).map(|f| &f.0)
    }

    pub fn contains(&self, build_path: &Path) -> bool {
        self.0.contains(build_path)
    }

    pub fn remove(&mut self, build_path: &Path) -> bool {
        self.0.remove(build_path)
    }

    pub fn iter(&self) -> impl Iterator<Item = &DerivedFile> {
        self.0.iter().map(|f| &f.0)
    }

    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.iter().map(|f| &f.build_path)
    }

    pub fn into_files(self) -> Vec<DerivedFile> {
        self.0.into_iter().map(|f| f.0).collect()
    }
}

#[cfg(test)]
mod derived_tests;
