//! The driver's handle on a file a step reads or writes.
//!
//! One file is an input of thousands of steps, and the driver holds it in its
//! map, in each step's input list and in the lists on the way there. A clone
//! is a count here, where the record itself is a path and a store name to
//! copy. Changing one through the handle copies the record first if another
//! holder has it, so a clone is still a value of its own.

use crate::task::{encoded_build_path, normal_spelling};
use anyhow::Context;
use deps_infer::c_include_parser::Files;
use deps_infer::last_name::LastName;
use harmonia_store_derivation::derivation::Derivation;
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::{StoreDir, StorePath};
use nix_ninja_task::derived_file::{
    split_encoded_list, write_shown, DerivedFile as Record, ENCODED_LIST_SEP,
};
use rustc_hash::FxHasher;
use std::borrow::{Borrow, Cow};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::ops::{Deref, DerefMut};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

#[derive(Clone)]
pub struct DerivedFile(Arc<Kept>);

/// The record, and what a set asks of its build path and of its line, once one
/// has: every step that reads the file asks again.
struct Kept {
    record: Record,
    path: OnceLock<OfPath>,
    line: OnceLock<Line>,
    /// Whether it is a directory of the store, once it is there.
    tree: OnceLock<bool>,
    /// Whether an outer output's path is in its line.
    outer: OnceLock<bool>,
    /// `place_of` its path.
    place: OnceLock<u64>,
    /// The hash of its path from the root where it is a header.
    header: OnceLock<Option<u64>>,
}

/// The file as `NIX_NINJA_INPUTS` spells it.
struct Line {
    text: Box<str>,
    hash: u64,
    /// Where in `text` the build path is.
    path: std::ops::Range<usize>,
}

impl Line {
    fn new(text: String) -> Self {
        let mut fx = FxHasher::default();
        text.hash(&mut fx);
        let path = encoded_build_path(&text);
        let start = path.as_ptr() as usize - text.as_ptr() as usize;
        Line {
            path: start..start + path.len(),
            hash: fx.finish(),
            text: text.into(),
        }
    }
}

#[derive(Clone, Copy)]
struct OfPath {
    hash: u64,
    kinds: Kinds,
    /// Whether `normal_spelling` leaves it as it is.
    normal: bool,
}

/// What a path's name makes the file, for the readers that look for one kind
/// among a step's inputs. Files of one name are of the same kinds.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Kinds(u8);

impl Kinds {
    pub const PYTHON: Kinds = Kinds(1);
    pub const TEMPLATE: Kinds = Kinds(2);
    /// `.grd` and `.grdp`.
    pub const GRD: Kinds = Kinds(4);
    /// Named as a program is: `.py`, or no extension.
    pub const PROGRAM: Kinds = Kinds(8);
    const OTHER: Kinds = Kinds(16);
    /// Below a `node_modules`, or in a directory whose name holds that.
    pub const NODE_MODULES: Kinds = Kinds(32);

    pub fn of(path: &Path) -> Kinds {
        let named = match path.last_ext() {
            None => Kinds::PROGRAM,
            Some(ext) if ext == "py" => Kinds::PYTHON | Kinds::PROGRAM,
            Some(ext) if ext == "template" => Kinds::TEMPLATE,
            Some(ext) if ext == "grd" || ext == "grdp" => Kinds::GRD,
            Some(_) => Kinds::OTHER,
        };
        if path.to_str().is_none_or(|p| p.contains("node_modules")) {
            named | Kinds::NODE_MODULES
        } else {
            named
        }
    }

    fn any_of(self, kinds: Kinds) -> bool {
        self.0 & kinds.0 != 0
    }
}

impl std::ops::BitOr for Kinds {
    type Output = Kinds;
    fn bitor(self, other: Kinds) -> Kinds {
        Kinds(self.0 | other.0)
    }
}

impl Clone for Kept {
    /// For a holder about to change it, so without what the record gave.
    fn clone(&self) -> Self {
        self.record.clone().into()
    }
}

impl From<Record> for Kept {
    fn from(record: Record) -> Self {
        Kept {
            record,
            path: OnceLock::new(),
            line: OnceLock::new(),
            tree: OnceLock::new(),
            outer: OnceLock::new(),
            place: OnceLock::new(),
            header: OnceLock::new(),
        }
    }
}

impl DerivedFile {
    fn of_path(&self) -> OfPath {
        *self.0.path.get_or_init(|| {
            let mut fx = FxHasher::default();
            self.build_path.hash(&mut fx);
            OfPath {
                hash: fx.finish(),
                kinds: Kinds::of(&self.build_path),
                normal: matches!(normal_spelling(&self.build_path), Cow::Borrowed(_)),
            }
        })
    }

    fn kept_line(&self, store_dir: &StoreDir) -> &Line {
        let line = (self.0.line).get_or_init(|| Line::new(self.to_encoded(store_dir)));
        debug_assert_eq!(*line.text, self.to_encoded(store_dir));
        line
    }

    /// What `to_encoded` answers, written once. A process has one store
    /// directory.
    pub fn line(&self, store_dir: &StoreDir) -> &str {
        &self.kept_line(store_dir).text
    }

    /// The build path as that line spells it.
    pub fn line_path(&self, store_dir: &StoreDir) -> &str {
        let line = self.kept_line(store_dir);
        &line.text[line.path.clone()]
    }

    /// What `named` answers of the line. It is asked once, so always with the
    /// same question: whether an outer output is named there.
    pub fn names_outer(&self, store_dir: &StoreDir, named: impl FnOnce(&str) -> bool) -> bool {
        *(self.0.outer).get_or_init(|| named(self.line(store_dir)))
    }

    /// What `hash` answers of the build path. It is asked once, so always with
    /// the same question: a header's path from the root as a hash, and nothing
    /// for another file. A process has one build directory.
    pub fn header_hash(
        &self,
        store_dir: &StoreDir,
        hash: impl FnOnce(&Path) -> Option<u64>,
    ) -> Option<u64> {
        *(self.0.header).get_or_init(|| hash(Path::new(self.line_path(store_dir))))
    }

    /// Whether this is a directory that is in the store by its own path. One a
    /// step makes is not: where that is, the step's result says.
    pub fn is_store_tree(&self, store_dir: &StoreDir) -> bool {
        if let Some(known) = self.0.tree.get() {
            return *known;
        }
        if !matches!(self.derived_path, SingleDerivedPath::Opaque(_)) {
            return false;
        }
        let there = deps_infer::c_include_parser::is_dir_once(&self.absolute_path(store_dir));
        there.is_some_and(|tree| *self.0.tree.get_or_init(|| tree))
    }

    pub fn is_of(&self, kinds: Kinds) -> bool {
        self.of_path().kinds.any_of(kinds)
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
        let by_place = self.place().cmp(&other.place());
        by_place.then_with(|| self.cmp_in_place(other))
    }
}

impl DerivedFile {
    fn place(&self) -> u64 {
        *(self.0.place).get_or_init(|| place_of(&self.derived_path))
    }

    /// The order of two files of one place.
    fn cmp_in_place(&self, other: &Self) -> Ordering {
        cmp_in_place(&self.derived_path, &other.derived_path).then_with(|| (**self).cmp(&**other))
    }
}

/// The order of two paths of one place. Most are outputs of one step, which
/// share its path, and there their names decide.
fn cmp_in_place(a: &SingleDerivedPath, b: &SingleDerivedPath) -> Ordering {
    use SingleDerivedPath::Built;
    match (a, b) {
        (
            Built {
                drv_path: a,
                output,
            },
            Built {
                drv_path: b,
                output: other,
            },
        ) if a == b => output.cmp(other),
        _ => a.cmp(b),
    }
}

/// Puts what steps make first among `files`, in its order, and leaves each file
/// once. What the store holds is in no order that says anything. They are
/// sorted with their places beside them, so that most of the files are not
/// looked at.
///
/// What was found for one list of made files is looked up by that list.
pub fn made_first_each_once(files: &mut Vec<DerivedFile>) {
    let made = |f: &DerivedFile| matches!(f.derived_path, SingleDerivedPath::Built { .. });
    // Files at different paths are different files.
    let rest = match paths_differ(files.iter()) {
        true => files.extract_if(.., |f| !made(f)).collect(),
        false => Vec::new(),
    };
    let placed = files.drain(..).map(|f| (f.place(), f));
    let mut placed: Vec<(u64, DerivedFile)> = placed.collect();
    placed.sort_unstable_by(|(at, a), (other_at, b)| {
        at.cmp(other_at).then_with(|| a.cmp_in_place(b))
    });
    placed.dedup_by(|(at, a), (other_at, b)| at == other_at && a.cmp_in_place(b).is_eq());
    files.extend(placed.into_iter().map(|(_, f)| f));
    files.extend(rest);
}

/// A number that puts paths in the order they have, where it tells them apart:
/// what a step makes before what the store holds, each by its store hash, which
/// is compared from its last byte.
fn place_of(path: &SingleDerivedPath) -> u64 {
    let hash = |path: &StorePath| {
        let hash: &[u8; 20] = path.hash().as_ref();
        u64::from_le_bytes(hash[12..].try_into().expect("eight bytes")) >> 1
    };
    match path {
        SingleDerivedPath::Opaque(path) => hash(path) | 1 << 63,
        SingleDerivedPath::Built { drv_path, .. } => match &**drv_path {
            SingleDerivedPath::Opaque(drv) => hash(drv),
            SingleDerivedPath::Built { .. } => 0,
        },
    }
}

/// Whether it is certain that no two of `files` have one build path, however
/// they are spelled.
pub fn paths_differ<'f>(files: impl Iterator<Item = &'f DerivedFile>) -> bool {
    let mut seen: rustc_hash::FxHashSet<u64> = Default::default();
    seen.reserve(files.size_hint().0);
    let mut files = files.map(DerivedFile::of_path);
    files.all(|path| path.normal && seen.insert(path.hash))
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
        kept.path = OnceLock::new();
        kept.line = OnceLock::new();
        kept.tree = OnceLock::new();
        kept.outer = OnceLock::new();
        kept.place = OnceLock::new();
        kept.header = OnceLock::new();
        &mut kept.record
    }
}

/// A step's inputs, one for each build path. The path is the record's own, so
/// the set holds no second copy of it.
#[derive(Default)]
pub struct InputSet {
    files: HashSet<ByPath, BuildHasherDefault<PathHasher>>,
    /// The kinds of every file put in, so a kind that is not there costs no
    /// walk over the set. One taken out leaves its kinds.
    kinds: Kinds,
}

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

struct ByPath<F = DerivedFile>(F);

impl<F: Borrow<DerivedFile>> Borrow<Path> for ByPath<F> {
    fn borrow(&self) -> &Path {
        &self.0.borrow().build_path
    }
}

impl<F: Borrow<DerivedFile>> Hash for ByPath<F> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u128(self.0.borrow().of_path().hash.into());
    }
}

impl<F: Borrow<DerivedFile>> PartialEq for ByPath<F> {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.0.borrow().build_path, &other.0.borrow().build_path);
        same_path(a, b)
    }
}

/// `a == b`, which takes both apart from their ends, answered by the last byte
/// of each where neither ends in a `/` or a `.`: two that differ there are two
/// names.
fn same_path(a: &Path, b: &Path) -> bool {
    let (x, y) = (a.as_os_str().as_bytes(), b.as_os_str().as_bytes());
    let plain_end = |p: &[u8]| p.last().is_some_and(|c| !b"/.".contains(c));
    if plain_end(x) && plain_end(y) && x.last() != y.last() {
        return false;
    }
    x == y || a == b
}

impl<F: Borrow<DerivedFile>> Eq for ByPath<F> {}

/// A step's inputs without the files it writes, each read at its build path:
/// what the include walk is given before the steps that make them are built.
/// Looked through in place, and put in a table when a path is first asked for.
pub struct InPlace<'a> {
    inputs: &'a [DerivedFile],
    outputs: &'a [PathBuf],
    table: OnceLock<HashSet<ByPath<&'a DerivedFile>, BuildHasherDefault<PathHasher>>>,
}

impl<'a> InPlace<'a> {
    pub fn new(inputs: &'a [DerivedFile], outputs: &'a [PathBuf]) -> Self {
        let table = OnceLock::new();
        InPlace {
            inputs,
            outputs,
            table,
        }
    }

    fn files(&self) -> impl Iterator<Item = &'a DerivedFile> {
        let outputs = self.outputs;
        let inputs = self.inputs.iter();
        inputs.filter(move |f| !outputs.iter().any(|o| same_path(o, &f.build_path)))
    }
}

impl Files for InPlace<'_> {
    fn get(&self, path: &Path) -> Option<&Path> {
        let table = self
            .table
            .get_or_init(|| self.files().map(ByPath).collect());
        table.get(path).map(|f| f.0.build_path.as_path())
    }

    fn entries<'e>(&'e self) -> Box<dyn Iterator<Item = (&'e Path, &'e Path)> + 'e> {
        let paths = self.files().map(|f| f.build_path.as_path());
        Box::new(paths.map(|p| (p, p)))
    }
}

impl InputSet {
    /// Adds `file`, in the place of one with its build path.
    pub fn put(&mut self, file: DerivedFile) {
        self.kinds = self.kinds | file.of_path().kinds;
        self.files.replace(ByPath(file));
    }

    /// Adds `file` unless one with its build path is there.
    pub fn put_if_absent(&mut self, file: &DerivedFile) {
        self.kinds = self.kinds | file.of_path().kinds;
        self.files.insert(ByPath(file.clone()));
    }

    /// The files of any of `kinds`, in the order `iter` has them.
    pub fn of_kind(&self, kinds: Kinds) -> impl Iterator<Item = &DerivedFile> {
        let there = self.kinds.any_of(kinds);
        let files = there.then(|| self.iter().filter(move |f| f.is_of(kinds)));
        files.into_iter().flatten()
    }

    /// Whether a file of the disk is in a directory that a step makes. Files
    /// arrive a directory at a time, so each of those is asked about once.
    pub fn holds_below_made(&self) -> bool {
        let is_made = |f: &DerivedFile| matches!(f.derived_path, SingleDerivedPath::Built { .. });
        if !self.iter().any(is_made) {
            return false;
        }
        let mut last = None;
        self.iter().filter(|f| !is_made(f)).any(|file| {
            let dir = file.build_path.parent();
            if last.replace(dir) == Some(dir) {
                return false;
            }
            let above = dir.into_iter().flat_map(Path::ancestors);
            above.filter_map(|a| self.get(a)).any(is_made)
        })
    }

    pub fn get(&self, build_path: &Path) -> Option<&DerivedFile> {
        self.files.get(build_path).map(|f| &f.0)
    }

    pub fn contains(&self, build_path: &Path) -> bool {
        self.files.contains(build_path)
    }

    pub fn remove(&mut self, build_path: &Path) -> bool {
        self.files.remove(build_path)
    }

    pub fn iter(&self) -> impl Iterator<Item = &DerivedFile> {
        self.files.iter().map(|f| &f.0)
    }

    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.iter().map(|f| &f.build_path)
    }

    pub fn into_files(self) -> Vec<DerivedFile> {
        self.files.into_iter().map(|f| f.0).collect()
    }
}

/// The lines of a step's `NIX_NINJA_INPUTS`, each once. A step's inputs are
/// held so until its derivation is whole: discovery adds to them and narrowing
/// takes most away again, and only what is left is put in order and written.
#[derive(Clone)]
pub struct InputLines<'a> {
    files: HashSet<ByLine, BuildHasherDefault<PathHasher>>,
    store_dir: &'a StoreDir,
}

#[derive(Clone)]
struct ByLine {
    file: DerivedFile,
    hash: u64,
}

impl ByLine {
    fn line(&self) -> &Line {
        self.file.0.line.get().expect("written when it was put in")
    }
}

impl Hash for ByLine {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u128(self.hash.into());
    }
}

impl PartialEq for ByLine {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.file.0, &other.file.0) || self.line().text == other.line().text
    }
}

impl Eq for ByLine {}

impl<'a> InputLines<'a> {
    pub fn new<'f>(
        files: impl IntoIterator<Item = &'f DerivedFile>,
        store_dir: &'a StoreDir,
    ) -> Self {
        let by_line = |file| Self::by_line(file, store_dir);
        InputLines {
            files: files.into_iter().map(by_line).collect(),
            store_dir,
        }
    }

    fn by_line(file: &DerivedFile, store_dir: &StoreDir) -> ByLine {
        ByLine {
            hash: file.kept_line(store_dir).hash,
            file: file.clone(),
        }
    }

    /// Adds the line of `file`, and whether it was not there.
    pub fn insert(&mut self, file: &DerivedFile) -> bool {
        self.files.insert(Self::by_line(file, self.store_dir))
    }

    pub fn contains(&self, file: &DerivedFile) -> bool {
        self.files.contains(&Self::by_line(file, self.store_dir))
    }

    pub fn remove(&mut self, file: &DerivedFile) -> bool {
        self.files.remove(&Self::by_line(file, self.store_dir))
    }

    pub fn store_dir(&self) -> &'a StoreDir {
        self.store_dir
    }

    pub fn iter(&self) -> impl Iterator<Item = &DerivedFile> {
        self.files.iter().map(|l| &l.file)
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|l| &*l.line().text)
    }

    /// The lines a derivation that was written out holds, each with the input
    /// it names.
    pub fn of(drv: &Derivation, store_dir: &'a StoreDir) -> anyhow::Result<Self> {
        let mut inputs: std::collections::HashMap<String, &SingleDerivedPath> = Default::default();
        for input in &drv.inputs {
            let mut shown = String::new();
            write_shown(&mut shown, store_dir, input);
            inputs.insert(shown, input);
        }
        let text = (drv.env.get(INPUTS)).map_or(Ok(""), |v| std::str::from_utf8(v))?;
        let mut lines = InputLines::new([], store_dir);
        for line in split_encoded_list(text) {
            let mut fields = line.split(':');
            let mut field = || fields.next().unwrap_or("");
            let (path, build_path, rel_path) = (field(), field(), field());
            let input = *(inputs.get(path))
                .with_context(|| format!("{line} names no input of {}", drv.name))?;
            let rel_path = (!rel_path.is_empty()).then(|| rel_path.into());
            let file = DerivedFile::new(input.clone(), build_path.into(), rel_path);
            anyhow::ensure!(file.line(store_dir) == line, "{line} reads as another line");
            lines.insert(&file);
        }
        Ok(lines)
    }

    /// Every input of a step whose lines these are, sorted and each once: what
    /// its lines name and `others`. One of `Built` comes with its placeholder,
    /// where a line has it.
    pub fn inputs_with<'s>(
        &'s self,
        others: &'s BTreeSet<SingleDerivedPath>,
    ) -> Vec<(&'s SingleDerivedPath, Option<&'s str>)> {
        let lines = self.files.iter().map(|l| {
            let shown = matches!(l.file.derived_path, SingleDerivedPath::Built { .. });
            let shown = shown.then(|| &l.line().text[..l.line().path.start - 1]);
            (l.file.place(), &l.file.derived_path, shown)
        });
        let others = others.iter().map(|path| (place_of(path), path, None));
        let mut all: Vec<_> = others.chain(lines).collect();
        all.sort_unstable_by(|(at, a, _), (other_at, b, _)| {
            at.cmp(other_at).then_with(|| cmp_in_place(a, b))
        });
        all.dedup_by(|(at, a, shown), (kept_at, kept, kept_shown)| {
            let same = at == kept_at && a == kept;
            if same {
                *kept_shown = kept_shown.or(*shown);
            }
            same
        });
        all.into_iter()
            .map(|(_, path, shown)| (path, shown))
            .collect()
    }

    /// Writes the lines into `drv`, with the inputs they name, and answers
    /// their build paths in the order written.
    pub fn write_to(&self, drv: &mut Derivation) -> Vec<&str> {
        drv.inputs
            .extend(self.iter().map(|f| f.derived_path.clone()));
        let (text, order) = self.text(&Default::default());
        drv.env.insert(INPUTS.into(), text.into());
        order
    }

    /// The lines as they are written, with the path `names` has for a
    /// placeholder in its place, and their build paths in that order.
    ///
    /// By build path, then by the whole line; never by the whole line alone. It
    /// opens with the store path, and for an input another step makes that is a
    /// placeholder derived from the producer's derivation: when the producer
    /// re-keys, its placeholder sorts elsewhere, the step then carries the same
    /// inputs in a different order, and content-addressed early cutoff never
    /// fires. The build path is stable.
    pub fn text(&self, names: &Names) -> (Vec<u8>, Vec<&str>) {
        let lines = self.files.iter().map(ByLine::line);
        let mut lines: Vec<_> = lines.map(|l| (&l.text[l.path.clone()], &*l.text)).collect();
        lines.sort_unstable();
        // A path is some way longer than the placeholder it replaces.
        let room = lines.iter().map(|(_, l)| l.len() + 1).sum::<usize>() + names.len() * 32;
        let mut out = Vec::with_capacity(room);
        for (_, line) in &lines {
            if !out.is_empty() {
                out.extend_from_slice(ENCODED_LIST_SEP.as_bytes());
            }
            let line = line.as_bytes();
            let named = (line.get(PLACEHOLDER) == Some(&b':'))
                .then(|| names.get(&line[..PLACEHOLDER]))
                .flatten();
            if let Some(path) = named {
                out.extend_from_slice(path);
            }
            out.extend_from_slice(&line[named.map_or(0, |_| PLACEHOLDER)..]);
        }
        (out, lines.into_iter().map(|(path, _)| path).collect())
    }
}

/// The path each placeholder stands for, by the placeholder.
pub type Names<'a> = rustc_hash::FxHashMap<&'a [u8], &'a [u8]>;

/// The length of a placeholder: a slash and a sha256 in Nix's base 32.
const PLACEHOLDER: usize = 53;

pub const INPUTS: &[u8] = b"NIX_NINJA_INPUTS";

#[cfg(test)]
mod derived_tests;
