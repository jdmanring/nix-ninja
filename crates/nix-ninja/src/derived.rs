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
use rustc_hash::FxHashSet;
use std::borrow::Borrow;
use std::hash::{Hash, Hasher};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DerivedFile(Arc<Record>);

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
        DerivedFile(Arc::new(record))
    }
}

impl Deref for DerivedFile {
    type Target = Record;
    fn deref(&self) -> &Record {
        &self.0
    }
}

impl DerefMut for DerivedFile {
    fn deref_mut(&mut self) -> &mut Record {
        Arc::make_mut(&mut self.0)
    }
}

/// A step's inputs, one for each build path. The path is the record's own, so
/// the set holds no second copy of it.
#[derive(Default)]
pub struct InputSet(FxHashSet<ByPath>);

struct ByPath(DerivedFile);

impl Borrow<Path> for ByPath {
    fn borrow(&self) -> &Path {
        &self.0.build_path
    }
}

impl Hash for ByPath {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.build_path.as_path().hash(state);
    }
}

impl PartialEq for ByPath {
    fn eq(&self, other: &Self) -> bool {
        self.0.build_path == other.0.build_path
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
