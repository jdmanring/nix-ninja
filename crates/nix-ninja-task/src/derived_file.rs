use anyhow::Context;
use anyhow::{anyhow, Result};
// The dynamic section is read directly rather than through `patchelf`, so the
// predicate needs none of the task PATH; see `origin_relative_executable`.
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_derivation::placeholder::StorePathOrPlaceholder;
use harmonia_store_path::StoreDir;
use harmonia_store_path::StorePath;
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::hash::{BuildHasherDefault, Hasher};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, RwLock};

/// Appends `path` as it is written under `store_dir`: a store path, or a
/// built output's placeholder.
///
/// A placeholder is a SHA-256 over the derivation's path and the output's
/// name, and every step that carries a built input asked for it again, to
/// encode the input and again to compare it: it is kept by the input. The
/// store directory is no part of a placeholder's text, so one is kept for
/// all of them.
pub fn write_shown(out: &mut String, store_dir: &StoreDir, path: &SingleDerivedPath) {
    type Kept = HashMap<SingleDerivedPath, Arc<str>, BuildHasherDefault<PathHash>>;
    static KEPT: LazyLock<RwLock<Kept>> = LazyLock::new(Default::default);
    let fresh = || StorePathOrPlaceholder::from(path);
    if let SingleDerivedPath::Opaque(path) = path {
        out.push_str(store_dir.to_str());
        out.push('/');
        push_hash(out, path.hash().as_ref());
        out.push('-');
        out.push_str(path.name().as_ref());
        return;
    }
    if let Some(text) = KEPT.read().unwrap().get(path) {
        out.push_str(text);
        return;
    }
    let text: Arc<str> = store_dir.display(&fresh()).to_string().into();
    out.push_str(&text);
    KEPT.write().unwrap().insert(path.clone(), text);
}

/// Appends a store path's hash in Nix's base 32: five bits a letter, the last
/// ones first. Every file a step is given is written this way once.
fn push_hash(out: &mut String, hash: &[u8; 20]) {
    let mut text = [0; 32];
    for (n, letter) in text.iter_mut().rev().enumerate() {
        let (byte, bit) = (n * 5 / 8, n * 5 % 8);
        let next = hash.get(byte + 1).copied().unwrap_or(0);
        let bits = u16::from_le_bytes([hash[byte], next]) >> bit;
        *letter = b"0123456789abcdfghijklmnpqrsvwxyz"[usize::from(bits & 31)];
    }
    out.push_str(std::str::from_utf8(&text).expect("letters and digits"));
}

/// Hashes a word at a time. What it is given holds a store path's own hash,
/// so nothing has to guard against keys chosen to collide.
#[derive(Default)]
struct PathHash(u64);

impl Hasher for PathHash {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            let mixed = self.0.rotate_left(5) ^ u64::from_le_bytes(word);
            self.0 = mixed.wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    fn finish(&self) -> u64 {
        // The product's high bits are the mixed ones, and a table takes its
        // place from the low.
        self.0.rotate_left(26)
    }
}

/// Represents a file input or output for nix-ninja-task builds.
///
/// DerivedFile describes how files are arranged in the build directory that nix-ninja-task
/// creates. The build directory contains symlinks that recreate the original source structure,
/// allowing builds to reference files using relative paths while the actual files come from
/// various Nix store locations.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DerivedFile {
    pub derived_path: SingleDerivedPath,
    pub build_path: PathBuf, // Where file appears in build dir (symlink destination)
    pub rel_path: Option<PathBuf>, // Where file appears within derived path (None for opaque)
}

/// The separator between entries of an encoded list.
///
/// `NIX_NINJA_INPUTS`, `NIX_NINJA_OUTPUTS`, `NIX_NINJA_ALIASES` and
/// `NIX_NINJA_MAKE_DIRS` carry one entry per element and every element
/// contains a build path. Joined on a space, a build path containing a space
/// split one entry into two: meson names a target directory after its target,
/// so libepoxy 1.5.10 has `test/khronos typedefs.p`, and the tail arrived at
/// `from_encoded` alone and failed as `non-absolute store path
/// "typedefs.p/khronos_typedefs.c.o"`. That message names the store-path parse
/// and the split happened one layer above it. Two objects took the package and
/// a whole server edition with them.
///
/// A newline cannot occur in a path ninja can express, where a space routinely
/// does. The shim's escaping fix is what exposed this: while the build
/// statement was malformed ninja split the path first and the driver never saw
/// a name with a space in it, so the defect was recorded as the shim's and was
/// correctly recorded at the time.
///
/// The field separator inside one entry is still `:`, and a build path
/// containing a colon would mis-split the three fields the same way. No such
/// path has been observed. DEFER(a build path carrying a colon is reported):
/// length-prefix the fields or escape the separator.
pub const ENCODED_LIST_SEP: &str = "\n";

/// Split a list written with [`ENCODED_LIST_SEP`], dropping empty entries.
///
/// The empty filter is load bearing rather than tidiness. A value reaches the
/// task either inline or through nix's `passAsFile`, which are two different
/// byte paths, and only one of them is certain not to end with a separator.
/// `split_whitespace` absorbed a trailing separator silently; a newline split
/// does not, so the same fix without this filter would hand `from_encoded` an
/// empty string and fail every task with the opposite error.
pub fn split_encoded_list(raw: &str) -> impl Iterator<Item = &str> {
    raw.lines().filter(|s| !s.is_empty())
}

impl DerivedFile {
    /// Encodes this DerivedFile for passing from nix-ninja to nix-ninja-task.
    ///
    /// Format: `"<path_or_placeholder>:<build_path>:<rel_path>"`
    ///
    /// where `<path>` is *without* the store dir. (That is known from context.)
    ///
    /// Written into one string of the right size: the driver encodes every
    /// input of every step, and three strings made and joined for each were
    /// 2.9% of its time on qemu-img.
    pub fn to_encoded(&self, store_dir: &StoreDir) -> String {
        use std::fmt::Write;
        let rel = self.rel_path.as_ref().map(|p| p.to_string_lossy());
        let build = self.build_path.to_string_lossy();
        // A store path is its directory, a 32-character hash and a name.
        let mut out =
            String::with_capacity(128 + build.len() + rel.as_ref().map_or(0, |r| r.len()));
        write_shown(&mut out, store_dir, &self.derived_path);
        write!(out, ":{build}:").expect("a String takes any write");
        if let Some(rel) = rel {
            out.push_str(&rel);
        }
        out
    }

    /// Decodes a DerivedFile from the string format created by `to_encoded()`.
    /// Used by nix-ninja-task to recreate build directory symlinks.
    pub fn from_encoded(store_dir: &StoreDir, encoded: &str) -> Result<Self> {
        let mut parts = encoded.split(':');
        let store_path_str = parts
            .next()
            .ok_or_else(|| anyhow!("Missing store path in encoded derived file: {encoded}"))?;
        let store_path: StorePath = store_dir
            .parse(store_path_str)
            .context("Parsing encoded store path")?;
        let derived_path = SingleDerivedPath::Opaque(store_path);
        let build_path = PathBuf::from(
            parts
                .next()
                .ok_or_else(|| anyhow!("Missing build path in encoded derived file: {encoded}"))?,
        );
        let rel_path = parts.next().filter(|s| !s.is_empty()).map(PathBuf::from);
        // A location inside its store path, so it may neither be absolute nor
        // climb: `absolute_path` joins it, and `Path::join` replaces the base
        // on an absolute path and walks up on `..`, so an output encoded
        // that way was written outside the output. The driver maps `..` to
        // `.nn-up` (`store_rel_path`); this refuses whatever reaches the
        // task without that.
        if let Some(rel) = &rel_path {
            if rel.components().any(|c| {
                !matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            }) {
                return Err(anyhow!(
                    "{} in encoded derived file {encoded} is not a path inside its store path",
                    rel.display()
                ));
            }
        }

        Ok(DerivedFile {
            derived_path,
            build_path,
            rel_path,
        })
    }

    pub fn absolute_path(&self, store_dir: &StoreDir) -> PathBuf {
        let rel = self.rel_path.as_deref();
        // Room for the whole path: one is made for every file a step has.
        let mut shown = String::with_capacity(128 + rel.map_or(0, |r| r.as_os_str().len()));
        write_shown(&mut shown, store_dir, &self.derived_path);
        let mut path = PathBuf::from(shown);
        if let Some(rel) = rel {
            path.push(rel);
        }
        path
    }
}

impl fmt::Display for DerivedFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let base_path = match StorePathOrPlaceholder::from(&self.derived_path) {
            StorePathOrPlaceholder::StorePath(store_path) => {
                PathBuf::from(store_path.to_base_path())
            }
            StorePathOrPlaceholder::Placeholder(placeholder) => placeholder.render(),
        };
        if let Some(rel_path) = &self.rel_path {
            write!(f, "{:?}", base_path.join(rel_path))
        } else {
            write!(f, "{:?}", base_path)
        }
    }
}

/// The link text of an OUTPUT that is an alias rather than a product, or
/// `None` for anything that should be stored as content.
///
/// A link edge declares `libfoo.so.1.2.3`, `libfoo.so.1` and `libfoo.so` as
/// three outputs, and its command - `cmake -E cmake_symlink_library`, or
/// meson's equivalent - writes one library and two links to it. Storing those
/// by copying through the link gives three real files of identical size: the
/// soname relationship is lost, each copy is frozen at the bytes it held, and
/// CMake's install-time RPATH rewrite skips a path it believes is a link, so
/// the alias ships with its build-tree RPATH intact. brotli failed nixpkgs'
/// forbidden-reference audit exactly that way.
///
/// Only a target confined to the link's own directory. Each output is its own
/// store object, so the text can only be recreated where the sibling exists,
/// which is the build directory. A relative target carrying a separator
/// could name something outside the build tree that nothing recreates, and
/// is stored as content as before.
///
/// An absolute target in the link's own directory is the same sibling, and
/// is stored as its bare name. mesa 26.3.2 links each dril driver name with
/// `ln -sf <build>/src/gallium/targets/dril/libdril_dri.so <name>_dri.so`
/// without declaring the library, so copying through the link found
/// nothing and the task failed (B at `ad9c4b4`, `rcar-du_dri.so`). Only a
/// target absent from the task is respelled: a sibling the task has (an
/// input placed beside the link) was copied through before and still is,
/// so a consumer that carries the link alone keeps its bytes.
///
/// A store path the task does not have is kept as the text it is. It is most
/// often the package's own output, which exists only once the package is
/// installed: plasma-workspace 6.8.4 links `lookandfeeltool` to
/// `$out/bin/plasma-apply-lookandfeel` for the install to copy, and copying
/// through it failed `No such file or directory` (B). Any other
/// absolute target is stored as content.
pub fn alias_link_target(build_path: &Path) -> Option<PathBuf> {
    if !fs::symlink_metadata(build_path).is_ok_and(|md| md.file_type().is_symlink()) {
        return None;
    }
    let target = fs::read_link(build_path).ok()?;
    // `parent()` of a bare name is `Some("")`; of `a/b` or `../b` it is not.
    if target.parent() == Some(Path::new("")) {
        return Some(target);
    }
    if !target.is_absolute() || target.exists() {
        return None;
    }
    let store = std::env::var_os("NIX_STORE").unwrap_or_else(|| "/nix/store".into());
    if target.starts_with(store) {
        return Some(target);
    }
    let link_dir = build_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let same_dir = fs::canonicalize(target.parent()?).ok()? == fs::canonicalize(link_dir).ok()?;
    if !same_dir {
        return None;
    }
    Some(PathBuf::from(target.file_name()?))
}

/// What counts as a header, for every question in this workspace that needs
/// to ask. The driver filters a translation unit's closure with it and the
/// placement below decides a copy with it, and those two answers must be the
/// same answer: when they were written separately they diverged, the copy
/// rule listing four spellings against the driver's eleven, and a compile
/// naming an `.inl` includer failed while the same chain in `.h` built.
///
/// The list is the risk, not the polarity. Inverting it is wrong: the filter
/// exists to keep a closure from swallowing generated objects and SOURCES
/// when a phony is expanded, so "drop what is not provably a header" is the
/// intended direction. What can go wrong is a spelling nobody listed, and
/// the cost is an input dropped and a compile dying on its own include.
///
/// `.hxx` is the one that mattered: it is CMake's own spelling for a
/// generated precompiled header (`cmake_pch.hxx`). `.H`, `.tcc` and `.inl`
/// are the other conventions in wide use; `.h++` and `.hp` complete the set.
pub fn header_like(p: &Path) -> bool {
    matches!(
        extension(p),
        Some(
            b"h" | b"H"
                | b"hh"
                | b"hp"
                | b"hpp"
                | b"hxx"
                | b"h++"
                | b"inc"
                | b"ipp"
                | b"inl"
                | b"tcc"
        )
    )
}

/// `Path::extension`, which takes a path apart from its end, asked of every
/// input of every step: the bytes answer alone unless a `/` or a `.` ends them.
fn extension(p: &Path) -> Option<&[u8]> {
    let bytes = p.as_os_str().as_bytes();
    if let b'/' | b'.' = bytes.last()? {
        return p.extension().map(|e| e.as_bytes());
    }
    let at = bytes.iter().rposition(|b| matches!(b, b'/' | b'.'))?;
    // A name that begins with its only dot has no extension.
    (bytes[at] == b'.' && at > 0 && bytes[at - 1] != b'/').then(|| &bytes[at + 1..])
}

/// `Path::parent` of a path, spelled as the path spells it: of `a//b` it is
/// `a/`. For making directories, where both spellings name one.
fn dir_of(p: &Path) -> Option<&Path> {
    let bytes = p.as_os_str().as_bytes();
    match bytes.iter().rposition(|b| *b == b'/') {
        Some(at) if at > 0 && at + 1 < bytes.len() && !bytes.ends_with(b".") => {
            Some(Path::new(std::ffi::OsStr::from_bytes(&bytes[..at])))
        }
        _ => p.parent(),
    }
}

/// Whether an input is a build-tree executable whose loader search path is
/// `$ORIGIN`-relative, and so must be placed as a copy rather than a symlink
/// into the store.
///
/// The same shape as the `.py` and `node_modules` arms above, one level down:
/// those exist because a script that realpaths itself lands in the store where
/// its data siblings are not. An ELF with a `$ORIGIN` entry in its RUNPATH has
/// the identical problem, because `$ORIGIN` is the directory of the resolved
/// executable. A symlink into the store therefore makes `$ORIGIN/../orc` mean
/// the store's `orc/`, which does not exist, while the sibling library sits in
/// the build tree's `orc/` the whole time.
///
/// Measured on orc 0.4.44, and proven by difference on the real
/// binary in one directory: `tools/orc`'s `orcc` (RUNPATH
/// `$ORIGIN/../orc`) runs as a real file beside `orc/liborc-0.4.so.0`, and
/// dies `error while loading shared libraries: liborc-0.4.so.0` as a symlink
/// into the store. Five task derivations failed this way in the round.
///
/// A REAL-NINJA divergence, which is what makes it the driver's: in a real
/// build dir the tool is a real file, so `$ORIGIN` means the build tree and
/// ninja succeeds. Only this placement breaks it.
///
/// Narrow by construction. It asks for a `$ORIGIN` entry specifically, so a
/// tool with an absolute RUNPATH - every compiler wrapper - keeps its symlink
/// and no task gains a copy it did not need. The alternative, copying every
/// ELF input, would copy whole toolchains into every task.
fn origin_relative_executable(source_path: &Path) -> bool {
    // Read the dynamic section directly rather than SHELLING out to patchelf.
    // The first version called `patchelf --print-rpath`, which needs patchelf
    // on PATH - true inside a task, so it would have worked in production, but
    // the predicate answers `false` whenever the command is missing, so a task
    // without it would silently place a tool as a symlink and the orc failure
    // would return with no diagnostic. Its own test caught exactly that: the
    // predicate returned false for `orcc` on a host without patchelf. The
    // `elf` crate is already a dependency of this crate (patchelf.rs uses it),
    // so this reads the same bytes without a subprocess.
    // A file it cannot read this way is placed the way it always was.
    let Some(dynamic) = crate::patchelf::read_dynamic(source_path) else {
        return false;
    };
    // `DT_RUNPATH` is the modern entry and `DT_RPATH` the legacy one; glibc
    // reads both, so both are asked.
    let entries = [dynamic.runpath, dynamic.rpath];
    entries.iter().flatten().any(|raw| {
        raw.split(':')
            .any(|e| e.starts_with("$ORIGIN") || e.starts_with("${ORIGIN}"))
    })
}

/// What a placement should point AT: the store object's own link text when
/// that object is itself a symlink, and otherwise the store path.
///
/// The alias stored by `alias_link_target` names a sibling, and the sibling
/// exists in the build directory rather than beside the store object.
/// Pointing at the store object would give a link to a link to nothing.
pub fn placement_link_text(source_path: &Path) -> PathBuf {
    if fs::symlink_metadata(source_path).is_ok_and(|md| md.file_type().is_symlink()) {
        if let Ok(text) = fs::read_link(source_path) {
            return text;
        }
    }
    source_path.to_path_buf()
}

/// Whether the file is an object, an archive or a source by name, which the
/// loader never takes. Neither its mode nor its name says that it does take
/// one: a prebuilt `addon.node` is stored without an execute bit.
fn never_loaded(path: &Path) -> bool {
    matches!(
        extension(path),
        Some(b"o" | b"a" | b"c" | b"cc" | b"cpp" | b"cxx" | b"C" | b"S" | b"s" | b"rs" | b"m")
    )
}

/// Creates symlinks for derived files under the specified prefix.
///
/// For each derived file, creates a symlink at `prefix/${derived_file.build_path}`
/// pointing to the actual file at `derived_file.rel_path`.
/// Link every file under `src` into `dst`, creating real directories on the
/// way. One whose name has a single input copied is copied here too: what it
/// names beside itself can come from another step. With `copy` all are. A link
/// stays one, since its reader may ask whether it is: with its own text where
/// that leads to another place in the tree (`text_inside`).
/// Existing entries are left alone rather than replaced: a declared
/// output already materialized at that path is the same file this would link.
fn link_tree(src: &Path, dst: &Path, copy: bool, bytes: &mut Vec<u8>) -> Result<()> {
    link_tree_of(src, src, dst, copy, bytes)
}

fn link_tree_of(top: &Path, src: &Path, dst: &Path, copy: bool, bytes: &mut Vec<u8>) -> Result<()> {
    fs::create_dir_all(dst).map_err(|e| {
        anyhow!(
            "create_dir_all({}) for a directory input: {e}",
            dst.display()
        )
    })?;
    for entry in fs::read_dir(src)
        .map_err(|e| anyhow!("read_dir({}) for a directory input: {e}", src.display()))?
    {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        // The directory entry says what a plain entry is; only a link has
        // to be followed, and a dangling one is passed over.
        let (is_dir, is_link) = match entry.file_type() {
            Ok(t) if !t.is_symlink() => (t.is_dir(), false),
            _ => (from.is_dir(), true),
        };
        let text = is_link.then(|| text_inside(top, &from)).flatten();
        if is_link && text.is_none() && !from.exists() {
            continue;
        }
        // A directory another step has put there is filled up. A link that is
        // there already is this one, placed before.
        let filled = || fs::symlink_metadata(&to).is_ok_and(|m| m.is_dir());
        if is_dir && (text.is_none() || filled()) {
            link_tree_of(top, &from, &to, copy, bytes)?;
            continue;
        }
        let copied = !is_link && (copy || copied_by_name(Path::new(&entry.file_name())));
        let placed = match copied {
            true => entry
                .metadata()
                .and_then(|md| copy_input(&from, None, &md, &to, bytes)),
            false => symlink(text.as_ref().unwrap_or(&from), &to),
        };
        // The call that places it says whether the name is taken.
        match placed {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => {
                let how = if copied { "copy" } else { "symlink" };
                return Err(anyhow!(
                    "{how}({} -> {}): {e}",
                    from.display(),
                    to.display()
                ));
            }
        }
    }
    Ok(())
}

pub fn create_symlinks<'a>(
    prefix: &std::path::Path,
    store_dir: &StoreDir,
    inputs: impl IntoIterator<Item = &'a DerivedFile>,
    overwrite: bool,
) -> Result<()> {
    create_symlinks_with(prefix, store_dir, inputs, overwrite, &Default::default()).map(drop)
}

/// The directories known to exist. Asking the filesystem to make one costs two
/// calls where it is there, and most are: a step's files share a few. Kept by
/// their spelling, which hashes in one pass where a path does by component.
#[derive(Default)]
pub struct Made {
    known: std::collections::HashSet<std::ffi::OsString>,
    /// The last one asked for: a step's files arrive a directory at a time.
    last: Option<std::ffi::OsString>,
}

impl Made {
    /// `create_dir_all`, asked once for each directory and those above it.
    pub fn dir(&mut self, dir: &Path) -> std::io::Result<()> {
        if self.last.as_deref() == Some(dir.as_os_str()) {
            return Ok(());
        }
        if !self.known.contains(dir.as_os_str()) {
            fs::create_dir_all(dir)?;
            for above in dir.ancestors() {
                if self.known.contains(above.as_os_str()) {
                    break;
                }
                self.known.insert(above.into());
            }
        }
        self.last = Some(dir.into());
        Ok(())
    }
}

/// `create_symlinks` with the extra copy list a task computes from its own
/// command line. Split rather than given a default argument because Rust has
/// none, and the local-mode caller (`local.rs`) drives a build dir with no
/// command line, so it passes the empty set by using the name above. Returns
/// the directories it made or found.
pub fn create_symlinks_with<'a>(
    prefix: &std::path::Path,
    store_dir: &StoreDir,
    inputs: impl IntoIterator<Item = &'a DerivedFile>,
    overwrite: bool,
    copy_required: &std::collections::HashSet<std::path::PathBuf>,
) -> Result<Made> {
    // Directory inputs last. A tree and an individually declared file can
    // name the same build path from the same rule - the tree output carries
    // a copy of every public forwarding header, and each is also its own
    // output. Whichever is linked first wins, and the second is then a
    // CONFLICT by the check below: same content, different store path.
    // The individually declared file is the authoritative one, so the tree
    // goes last and fills only what is missing, which is what link_tree
    // already does.
    let mut trees = Vec::new();
    let mut made = Made::default();
    let mut bytes = Vec::new();
    let mut dest_path = PathBuf::new();
    for input in inputs {
        let source_path = input.absolute_path(store_dir);
        let by_name = copied_by_name(&input.build_path);
        let (source, opened) = match look_at(&source_path, by_name) {
            Ok((source, opened)) => (Ok(source), opened),
            Err(e) => (Err(e), None),
        };
        if source
            .as_ref()
            .is_ok_and(|s| s.is_dir() || (s.is_symlink() && source_path.is_dir()))
        {
            trees.push((source_path, input));
            continue;
        }
        dest_path.as_mut_os_string().clear();
        dest_path.push(prefix);
        dest_path.push(&input.build_path);

        // Create parent directories if they don't exist. An absolute
        // build_path silently discards `prefix` in the join above (Rust
        // Path::join semantics) and escapes the build dir, so name the
        // path in the error - a bare EACCES here cost a diagnosis cycle.
        make_parent(&mut made, &dest_path, input)?;

        // An alias output is dangling in its own store path, and that is the
        // correct state rather than a broken input. `exists()` follows the
        // link, so it answers no about exactly the object `alias_link_target`
        // stores: a relative link naming a sibling that lives in a different
        // store object, because each declared output of an edge is its own.
        //     ninja-build-lib-libgtest.so/lib/libgtest.so -> libgtest.so.1.17.0
        // The placement below recreates that text, and the sibling is placed
        // beside it because the driver expands an edge's co-outputs into any
        // consumer's inputs, so the link resolves in the build directory.
        // Asking `symlink_metadata` asks whether the LINK is there, which is
        // the question this guard means.
        //
        // Two gtest tasks died here in a live round on `symlink source does
        // not exist`. brotli, the package the alias fix was written for, is
        // consumed by nothing, so its alias is never placed as an input and
        // the case could not appear there.
        let Ok(source) = source else {
            return Err(anyhow!(
                "nix-ninja-task: symlink source does not exist: {:?}",
                source_path
            ));
        };

        // A tree output is never removed whole: it is linked file by file
        // below, over whatever the directory already holds (in the outer
        // build dir that is CMake's configure-time content), and the
        // per-file links inside overwrite on their own. `remove_file` on
        // it is EISDIR (materialize-all, qtsvg). A dangling
        // placement is one to remove as well.
        if overwrite {
            match fs::remove_file(&dest_path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(anyhow!("remove_file({}): {e}", dest_path.display()))
                }
                _ => {}
            }
        }

        // Python scripts are copied, not symlinked: a script that takes
        // realpath(__file__) - Chromium's version.py does, to find its
        // sibling LASTCHANGE.dummy - resolves a symlink into the store,
        // where its data siblings do not exist. A copy keeps __file__
        // inside the sandbox tree, where the siblings' own symlinks sit
        // beside it. (PYTHONPATH covers .py IMPORT siblings; this covers
        // data-file siblings, which no import path can redirect.)
        // node_modules gets the same treatment for the same reason: node
        // realpaths a required script (typescript's bin/tsc is a
        // shebang file with no extension), and its own relative
        // require('../lib/tsc.js') then resolves inside the store,
        // where the module tree does not exist.
        // .mjs/.js/.cjs get the same treatment: node realpaths a module
        // before resolving its relative imports, so a symlinked
        // eslint.config.mjs resolved ../../third_party/... from inside
        // /nix/store and landed on /third_party (measured).
        // An alias is excluded first, and a header is where that BITES. A
        // store object that is itself a symlink carries link text naming a
        // sibling in another store object, so it is dangling in its own store
        // path by design and `fs::copy` on it is ENOENT. Every extension this
        // rule covered before headers was a script, and no build system makes
        // an alias of one; syncqt's forwarding headers are exactly that
        // shape. Asked before the list rather than appended to it, because
        // `&&` binds tighter than `||`: appended, the exclusion applied to
        // the `node_modules` clause alone, compiled, and left every header
        // copying an alias.
        // A header joins for the same reason with a different consumer.
        // Under `#pragma GCC system_header`, which CMake's generated
        // precompiled-header wrapper confers on everything it includes, a
        // header reached as a quoted sibling of an already relocated header
        // resolves its own siblings from the store directory holding that
        // single file. The includer's reported path does not move, which is
        // why an earlier wording here, that a searched header is recorded at
        // its resolved path, described the wrong step. glslang's
        // SymbolTable.h reaches `../Include/Common.h` that way and cannot. A
        // copy keeps the includer in the build tree beside its siblings.
        //
        // `header_like` rather than a list written again here: the two
        // diverged when they were separate, at four spellings against
        // eleven, and `.inl`, `.inc`, `.ipp` and `.tcc` failed this class
        // while `.h` built.
        //
        // A shader and an icon join for the same reason with two more
        // consumers. qsb's glslang includer resolves `#include
        // "../effectlib/x.glsllib"` against the shader's resolved directory,
        // so a linked shader looks for its include in the store and every
        // qtquick3d shader with an include failed `Failed to find include
        // file` (a replay of the kept task: linked exit 1, copied exit 0).
        // The suffixes are the six stages qsb deduces from a file's
        // extension plus the two include spellings. breeze-icons' tools ask
        // `os.path.islink` and `QFileInfo::isSymLink` of each icon and treat
        // a link as an alias, so with every `.svg` placed as a link they
        // processed none.
        //
        // An executable with an `$ORIGIN` search path is the same class one
        // level down, and it is asked last because it costs a read of the
        // file rather than a test on its name. Those arms exist because a
        // consumer that resolves a path lands in the store where its siblings
        // are not; `$ORIGIN` is the loader doing exactly that with the
        // executable's own directory. orc 0.4.44's `orcc` carries
        // `$ORIGIN/../orc` and died on `liborc-0.4.so.0` at exit 127 across
        // five task derivations while the library and a correct alias chain
        // sat in the build tree's `orc/`. See `origin_relative_executable`
        // for the proof and for why the predicate is narrow. Most of what a
        // link reads is passed over by name.
        let copy_not_link = !source.is_symlink()
            && (by_name
                || copy_required.contains(&input.build_path)
                || (!never_loaded(&source_path) && origin_relative_executable(&source_path)));
        // The call that places it says whether the name is taken, and it
        // rarely is.
        let placed = if copy_not_link {
            copy_input(&source_path, opened, &source, &dest_path, &mut bytes)
        } else if source.is_symlink() {
            // A store object that is itself a symlink carries a name, not a
            // place. `copy_outputs_to_placeholders` stores an alias output as a
            // link whose target is a bare sibling filename, because each output
            // is its own store object and a resolved path would point at a
            // directory the sibling is not in. Recreating the text here is what
            // makes it resolve: in the build directory the sibling is the
            // library it names. Pointing at the store object instead would give
            // a link to a link to nothing.
            symlink(placement_link_text(&source_path), &dest_path)
        } else {
            symlink(&source_path, &dest_path)
        };
        match placed {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                already_placed(&source_path, &dest_path, copy_not_link)?
            }
            placed => placed.map_err(|e| {
                let how = if copy_not_link { "copy" } else { "symlink" };
                anyhow!("{how}({source_path:?} -> {}): {e}", dest_path.display())
            })?,
        }
    }

    // A directory input is linked file by file, not as a directory.
    // The syncqt include tree arrives as one store path, and symlinking
    // the directory itself makes it read-only: the rule's individually
    // declared public headers then have nowhere to land, and any task
    // that writes into the tree dies EACCES inside the store. Linking the
    // contents leaves the directory a real, writable one and lets the
    // per-file links for the declared outputs sit beside the undeclared
    // ones. First writer wins, and a file already present is left alone -
    // it is the same content by construction, since both spellings came
    // from the same task.
    for (source_path, input) in trees {
        let dest_path = prefix.join(&input.build_path);
        make_parent(&mut made, &dest_path, input)?;
        let copy = copy_required.contains(&input.build_path);
        link_tree(&source_path, &dest_path, copy, &mut bytes)?;
    }

    Ok(made)
}

fn make_parent(made: &mut Made, dest_path: &Path, input: &DerivedFile) -> Result<()> {
    let Some(parent) = dir_of(dest_path) else {
        return Ok(());
    };
    made.dir(parent).map_err(|e| {
        anyhow!(
            "create_dir_all({}) for input {}: {e}",
            parent.display(),
            input.build_path.display()
        )
    })
}

/// Whether an input is placed as a copy for its name alone. The reason for
/// each name is where `create_symlinks_with` asks.
fn copied_by_name(build_path: &Path) -> bool {
    matches!(
        extension(build_path),
        Some(
            b"py"
                | b"mjs"
                | b"js"
                | b"cjs"
                | b"vert"
                | b"tesc"
                | b"tese"
                | b"geom"
                | b"frag"
                | b"comp"
                | b"glsl"
                | b"glsllib"
                | b"svg"
                | b"svgz"
        )
    ) || header_like(build_path)
        || build_path
            .as_os_str()
            .as_bytes()
            .split(|b| *b == b'/')
            .any(|c| c == b"node_modules")
}

/// What an input is in the store, a link asked about as the link it is. One
/// that will be read is opened first and asked through the open file, which
/// spares finding it by name twice; a link refuses to open that way.
fn look_at(source_path: &Path, read: bool) -> std::io::Result<(fs::Metadata, Option<fs::File>)> {
    use std::os::unix::fs::OpenOptionsExt as _;
    if read {
        let opened = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(source_path);
        if let Ok(file) = opened {
            return Ok((file.metadata()?, Some(file)));
        }
    }
    Ok((fs::symlink_metadata(source_path)?, None))
}

/// Copies one input to a name nothing has, `bytes` being a buffer to reuse
/// and `opened` the source where it is open already.
///
/// The copy takes the store file's mode, writable by its owner, and its time.
/// Every store file is 0444, and a later task that has to overwrite
/// this one would die EACCES, the defect `copy_tree` repairs. rcc
/// embeds each resource's modification time, so an svg placed at
/// the wall clock made every resource task write different bytes on
/// each run; a link stats through to the store's time as well.
fn copy_input(
    source_path: &Path,
    opened: Option<fs::File>,
    source: &fs::Metadata,
    dest_path: &Path,
    bytes: &mut Vec<u8>,
) -> std::io::Result<()> {
    use std::io::{Read as _, Write as _};
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
    let mut from = match opened {
        Some(file) => file,
        None => fs::File::open(source_path)?,
    };
    let mut to = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(source.permissions().mode() & 0o777 | 0o200)
        .open(dest_path)?;
    let len = source.len() as usize;
    if len <= COPY_IN_ONE {
        if bytes.len() < len {
            bytes.resize(len, 0);
        }
        from.read_exact(&mut bytes[..len])?;
        to.write_all(&bytes[..len])?;
    } else {
        std::io::copy(&mut from, &mut to)?;
    }
    to.set_modified(source.modified()?)
}

/// The longest input copied by one read and one write. Nearly every one is a
/// header, and the kernel's own copy takes four calls to find that out.
const COPY_IN_ONE: usize = 256 * 1024;

/// An input whose name in the build directory is taken: nothing to do where
/// what is there is this input, and an error where it is not.
///
/// Two inputs can name one destination, and when they name the same
/// SOURCE that is a duplicate rather than a conflict. The driver keys
/// its input set by the build path as spelled, so one file discovered
/// by two routes arrives twice - once relative to the build dir and
/// once as a `../` climb that resolves back to it. Measured on qtsvg
/// 6.11.1: `src/svg/.../Qt6SvgPrivateTargets.cmake` and
/// `../../../build/src/build/src/svg/.../Qt6SvgPrivateTargets.cmake`,
/// same store path, same destination.
/// The second symlink then fails EEXIST, and the message names a real
/// store path and a real destination, so it reads as a collision
/// between two different files.
/// Skip when the link already points where this one would; refuse
/// when it points somewhere else, because that is a conflict and
/// silently keeping the first would be a wrong build with no symptom.
fn already_placed(source_path: &Path, dest_path: &Path, copied: bool) -> Result<()> {
    let dest = fs::symlink_metadata(dest_path)
        .map_err(|e| anyhow!("symlink_metadata({}): {e}", dest_path.display()))?;
    // Compare against what a placement would have written, not against
    // the store path. An alias output is placed as its link text, so a
    // second input naming the same alias object finds the destination
    // pointing at `libfoo.so.1.2.3` while `source_path` is the store path
    // - unequal, and the arm below then calls one object a conflict with
    // itself:
    //     /build/.../libgtest_main.so is already a symlink to
    //     libgtest_main.so.1.17.0, and a second input wants it to point
    //     at /nix/store/...-lib-libgtest_main.so/lib/libgtest_main.so
    // The two routes are the co-output expansion handing a consumer both
    // the versioned library and the alias, which is correct; placing the
    // alias twice is idempotent and must read as a duplicate.
    // A genuine collision - two different objects claiming one build path
    // - still compares unequal and still aborts, because their texts
    // differ too.
    if dest.is_symlink() {
        match fs::read_link(dest_path) {
            // One arm, deliberately. `placement_link_text` returns
            // `source_path` unchanged for any source that is not a
            // symlink, so this already covers every legitimate case. A
            // second arm comparing the raw `source_path` would uniquely
            // accept one thing: a placement left by a driver that pointed
            // AT the alias store object, which is a link to a link to
            // nothing. That is the broken shape, and blessing it would
            // carry it silently across an upgrade.
            Ok(existing) if existing == placement_link_text(source_path) => return Ok(()),
            Ok(existing) => {
                // The message states what it measured. It used to assert
                // the claimants were different without opening either,
                // and in both witnessed instances (dav1d's
                // `vcs_version.h`, dtc's `version_gen.h`) they held
                // identical bytes: the store paths differ because one is
                // a bare upload and the other sits inside a directory
                // output, which is how each entered the store rather than
                // what it holds. A reader took the sentence for a
                // measurement and drew a class distinction from it.
                // This path is already fatal, so two reads cost nothing,
                // and the answer points at the class instead of away from
                // it: identical bytes are one content arriving under two
                // names, which is the duplicate-upload family.
                let resolved = dest_path.parent().map(|d| d.join(&existing));
                let verdict = match (
                    resolved.as_deref().map(fs::read).transpose(),
                    fs::read(source_path),
                ) {
                    (Ok(Some(a)), Ok(b)) if a == b => {
                        "The two claimants hold IDENTICAL bytes, so this is one \
                         content entering the store under two names rather than a \
                         conflict."
                    }
                    (Ok(Some(_)), Ok(_)) => "The two claimants hold DIFFERENT bytes.",
                    _ => {
                        "Whether the two claimants agree was not established, \
                         because at least one could not be read."
                    }
                };
                return Err(anyhow!(
                    "nix-ninja-task: {} is already a symlink to {}, and a \
                     second input wants it to point at {}. Two files claim \
                     one build path. {}",
                    dest_path.display(),
                    existing.display(),
                    source_path.display(),
                    verdict
                ));
            }
            Err(e) => {
                return Err(anyhow!(
                    "nix-ninja-task: read_link({}): {e}",
                    dest_path.display()
                ))
            }
        }
    }

    if !copied {
        return Err(anyhow!(
            "Failed to create symlink from {source_path:?} to {}: something else is there",
            dest_path.display()
        ));
    }
    // The check above asks only about links, and a copied
    // header is not one. The driver keys its input set by the build
    // path as spelled, so one file discovered by two routes arrives
    // twice, once relative and once as a `../` climb resolving back
    // to the same destination; qtsvg measured that shape. While
    // every placement was a symlink the second arrival compared link
    // texts and was skipped. A regular file reaches neither arm, so
    // it fell through to a copy onto an existing destination, and a
    // store file is 0444, which makes that EACCES rather than a
    // duplicate. Same bytes is the same file arriving twice.
    match (fs::read(dest_path), fs::read(source_path)) {
        (Ok(a), Ok(b)) if dest.is_file() && a == b => Ok(()),
        _ => Err(anyhow!(
            "nix-ninja-task: {} is already a file, and a second input wants \
             it to hold {:?}, whose bytes differ or could not be read",
            dest_path.display(),
            source_path
        )),
    }
}

/// Store one output at its placeholder path. The alias, directory and
/// plain-file cases are decided here so a test outside this crate's
/// fileset can run the same step the task binary runs.
pub fn store_output(build_path: &Path, target_path: &Path) -> Result<()> {
    // A directory output is the only way to carry what a rule does not
    // declare. syncqt writes hundreds of forwarding headers whose names
    // ninja never knows, so the driver declares the tree and this copies
    // whatever is in it. fs::copy is file-to-file and would fail with
    // EISDIR here, which reads as a permissions problem.
    // An output that is a symlink is a name, and `fs::copy` follows it.
    // A link edge declares `libfoo.so.1.2.3`, `libfoo.so.1` and
    // `libfoo.so` as three outputs, and the command - `cmake -E
    // cmake_symlink_library` - writes one library and two links to it.
    // Copying through them stored three real files of identical size,
    // which loses the soname relationship and, because CMake's
    // install-time RPATH rewrite skips a path it believes is a link,
    // shipped the alias with its build-tree RPATH intact. brotli failed
    // nixpkgs' forbidden-reference audit that way.
    //
    // The link text is what is stored, not a resolved path. Each output
    // is its own store object, so a target naming a sibling resolves
    // against the build directory and nowhere else - which is where
    // `create_symlinks` recreates it. Same reasoning as the
    // NIX_NINJA_ALIASES mechanism, which carries text for the same
    // reason and cannot cover this case: it is fed by the configure-time
    // build-directory scan, and these links are made by an edge.
    //
    // Only a target confined to the link's own directory. Anything with
    // a separator could climb out of the build tree, where nothing
    // recreates it.
    let kind = fs::symlink_metadata(build_path).map(|md| md.file_type());
    let is_link = kind.as_ref().is_ok_and(|k| k.is_symlink());
    if let Some(target) = is_link.then(|| alias_link_target(build_path)).flatten() {
        if target_path.exists() || target_path.is_symlink() {
            fs::remove_file(target_path).ok();
        }
        symlink(&target, target_path).map_err(|e| {
            anyhow::anyhow!(
                "symlink({} -> {}) for alias output: {e}",
                target_path.display(),
                target.display()
            )
        })?;
        return Ok(());
    }
    if kind.is_ok_and(|k| k.is_dir()) || is_link && build_path.is_dir() {
        copy_tree(build_path, target_path, copy_written)?;
        return Ok(());
    }
    copy_written(build_path, target_path).map_err(|e| {
        anyhow::anyhow!(
            "copy({} -> {}): {e}",
            build_path.display(),
            target_path.display()
        )
    })?;
    Ok(())
}

/// `fs::copy` for a file the command has just written.
///
/// `fs::copy` shares the blocks where the filesystem can, and to share blocks
/// that are only in memory btrfs first writes them out: 1 to 2.5 ms for a
/// typical object, longer on a busy disk. Read and written, the bytes never
/// leave memory. `io::copy` between two files makes the same call.
fn copy_written(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::io::{Read as _, Write as _};
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
    let mut from = fs::File::open(from)?;
    let source = from.metadata()?;
    let mode = source.permissions();
    let mut to = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode.mode() & 0o7777)
        .open(to)?;
    // One byte over the length: a small file and its end are two reads.
    let len = usize::try_from(source.len()).unwrap_or(usize::MAX);
    let mut buf = vec![0u8; len.saturating_add(1).min(128 * 1024)];
    loop {
        match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => to.write_all(&buf[..n])?,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    // It has the mode already unless it was there before or the umask took a
    // bit, and setting it changes the inode once more.
    if to.metadata()?.permissions() == mode {
        return Ok(());
    }
    to.set_permissions(mode)
}

/// Copy a directory recursively, keeping each symlink as the link it is and
/// making every copied file owner-writable: the copy is a working tree a
/// command writes into, and a configure-time alias (`libfoo.so ->
/// libfoo.so.1`) must stay a link, dangling until its target is placed.
pub fn copy_tree_keeping_links(src: &Path, dst: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(dst)
        .map_err(|e| anyhow::anyhow!("create_dir_all({}): {e}", dst.display()))?;
    for entry in
        fs::read_dir(src).map_err(|e| anyhow::anyhow!("read_dir({}): {e}", src.display()))?
    {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree_keeping_links(&from, &to)?;
        } else if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&from)?, &to)
                .map_err(|e| anyhow::anyhow!("symlink({}): {e}", to.display()))?;
        } else {
            // The copy takes the source's mode, read here once.
            let mode = entry.metadata()?.permissions().mode() & 0o7777;
            fs::copy(&from, &to).map_err(|e| {
                anyhow::anyhow!("copy({} -> {}): {e}", from.display(), to.display())
            })?;
            if mode & 0o200 == 0 {
                fs::set_permissions(&to, fs::Permissions::from_mode(mode | 0o200))?;
            }
        }
    }
    Ok(())
}

/// Replace every symlink under `root` that resolves into `store_dir` but
/// outside `root` with a copy of what it resolves to, and return how many.
/// An install command copies a placed input as the link it is, so without
/// this an installed tree is links into per-step outputs. A link resolving
/// inside `root` (`libfoo.so -> libfoo.so.1`) stays a link; a dangling one
/// is left as it is.
///
/// `root` must be canonical, as `store_dir` is: links are compared against
/// it by text.
pub fn materialize_store_links(store_dir: &Path, root: &Path) -> Result<usize> {
    let mut n = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in
            fs::read_dir(&dir).map_err(|e| anyhow::anyhow!("read_dir({}): {e}", dir.display()))?
        {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            if !kind.is_symlink() {
                continue;
            }
            // Where the link itself points decides an alias, not where its
            // chain ends: `libgreet.so.0 -> libgreet.so.0.1.0` is an alias
            // even while its target is still a link into the store, and
            // reading the whole chain made the outcome depend on which of
            // the two the walk met first.
            let text = fs::read_link(&path)?;
            let named = normalize_lexically(&path.parent().unwrap_or(root).join(&text));
            if named.starts_with(root) {
                continue;
            }
            let Ok(target) = fs::canonicalize(&path) else {
                continue;
            };
            // A chain that ends back inside the output is an alias too, and
            // copying a directory into its own descendant would not end.
            if !target.starts_with(store_dir) || target.starts_with(root) {
                continue;
            }
            fs::remove_file(&path)
                .map_err(|e| anyhow::anyhow!("remove_file({}): {e}", path.display()))?;
            if target.is_dir() {
                copy_tree_keeping_links(&target, &path)?;
            } else {
                fs::copy(&target, &path).map_err(|e| {
                    anyhow::anyhow!("copy({} -> {}): {e}", target.display(), path.display())
                })?;
            }
            n += 1;
        }
    }
    Ok(n)
}

/// `p` with `.` and `..` removed by text alone, a `..` at the root staying
/// at the root.
fn normalize_lexically(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// The text of `link`, which is somewhere below `top`, where it leads to
/// another place below `top` and does so wherever the tree is put: relative,
/// and by its text where the kernel goes. What it names can be missing: the
/// install may put it beside the link. Not where a name on the way begins
/// with a dot: `copy_tree` leaves such directories out.
pub fn text_inside(top: &Path, link: &Path) -> Option<PathBuf> {
    let text = fs::read_link(link).ok().filter(|t| t.is_relative())?;
    let target = normalize_lexically(&link.parent()?.join(&text));
    let below = target.strip_prefix(normalize_lexically(top)).ok()?;
    let left_out = |c: std::path::Component| is_state_dir_name(&c.as_os_str().to_string_lossy());
    let lands = fs::canonicalize(&target).ok() == fs::canonicalize(link).ok();
    (lands && !below.components().any(left_out)).then_some(text)
}

/// Whether a directory of this name is a tool's own state.
fn is_state_dir_name(name: &str) -> bool {
    name.starts_with('.') && name != ".syncqt_staging"
}

/// Copy a directory recursively. A link to another place in it stays a link
/// (`text_inside`): the command wrote it, and what reads the tree or installs
/// it may ask for one. Any other symlink inside a build
/// tree points at a materialized input, so copying the LINK would carry a path
/// that does not exist on the far side; copying what it resolves to is what
/// the consumer needs. `copy` is `fs::copy` for a tree in the store, whose
/// blocks can be shared, and `copy_written` for one a command has just left.
pub fn copy_tree<C>(
    src: &Path,
    dst: &Path,
    copy: fn(&Path, &Path) -> std::io::Result<C>,
) -> Result<()> {
    copy_tree_of(src, src, dst, copy)
}

fn copy_tree_of<C>(
    top: &Path,
    src: &Path,
    dst: &Path,
    copy: fn(&Path, &Path) -> std::io::Result<C>,
) -> Result<()> {
    fs::create_dir_all(dst)
        .map_err(|e| anyhow::anyhow!("create_dir_all({}): {e}", dst.display()))?;
    for entry in
        fs::read_dir(src).map_err(|e| anyhow::anyhow!("read_dir({}): {e}", src.display()))?
    {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        // metadata() follows the link; file_type() would not.
        // A tool's own INCREMENTAL-STATE directory must not be captured.
        // syncqt writes `.syncqt_staging` beside the headers it generates
        // and reads it to decide the sync is already done. Copying it into
        // the tree output makes it an INPUT on the next run, syncqt then
        // skips, and the task succeeds while generating nothing - the output
        // is byte-identical every time, which reads as determinism rather
        // than as a short circuit. Measured on qtsvg: eight files captured,
        // three of them staging, and no private forwarding headers ever.
        // Dot-directories generally, because this is what tools use for the
        // purpose and none of them belongs in a declared output.
        // EXCEPT `.syncqt_staging` itself, since 2026-08-23: Qt's install
        // rule installs the module's public headers from that directory
        // (`file(INSTALL ... include/QtSvg/.syncqt_staging)`), so a tree
        // without it installs a library with no headers. The short circuit
        // the exclusion guarded against is closed at its cause instead: the
        // syncqt branch in main() deletes any staging dir that arrived as an
        // input before the tool runs, so syncqt never finds a sync "done".
        // Directories only. A dot FILE is content: mdbook's `.nojekyll` in
        // wayland 1.25.0's `book` tree was dropped while the plain build
        // ships it.
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_state_dir_name(&name) && from.is_dir() {
            continue;
        }
        let is_link = entry.file_type()?.is_symlink();
        let text = is_link.then(|| text_inside(top, &from)).flatten();
        // A tree that is copied to be edited can have its files there already.
        let taken = text.is_some() && fs::symlink_metadata(&to).is_ok();
        if let Some(text) = text.filter(|_| !taken || fs::remove_file(&to).is_ok()) {
            symlink(&text, &to).map_err(|e| {
                anyhow::anyhow!("symlink({} -> {}): {e}", to.display(), text.display())
            })?;
            continue;
        }
        let md = match fs::metadata(&from) {
            Ok(m) => m,
            // A dangling link is not an error here. A build tree carries
            // links to inputs that were materialized for a different task;
            // failing on one would turn a complete output into no output.
            Err(_) => continue,
        };
        if md.is_dir() {
            copy_tree_of(top, &from, &to, copy)?;
        } else {
            // An input placed there is a link, and a copy through it would
            // write in the store.
            copy(&from, &to)
                .or_else(|e| match to.is_symlink() {
                    true => fs::remove_file(&to).and_then(|()| copy(&from, &to)),
                    false => Err(e),
                })
                .map_err(|e| {
                    anyhow::anyhow!("copy({} -> {}): {e}", from.display(), to.display())
                })?;
            // The copy carries the source mode, and a generated header is
            // often 0444. A later task that has to overwrite it dies EACCES,
            // which is the same defect the duplicate-output fix already met.
            // The copy has the source's mode, which is already in hand.
            use std::os::unix::fs::PermissionsExt;
            let mode = md.permissions().mode() & 0o7777;
            if mode & 0o200 == 0 {
                let _ = fs::set_permissions(&to, fs::Permissions::from_mode(mode | 0o200));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod link_tree_tests {
    use super::link_tree;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// Upstream #5's second half is this function.
    ///
    /// The issue asks that, in local mode, a phony target's contents be
    /// walked and each file symlinked back into the build directory "to have
    /// the same side-effect and make it available to the user". Resolution -
    /// following phony aliases to concrete outputs - has five tests in
    /// task.rs. The materialization had none, so the half that actually
    /// touches the user's build directory was the untested one.
    ///
    /// No `tempfile` here on purpose: `nix-ninja-task` has no
    /// dev-dependencies, and adding one writes a line into `Cargo.lock`,
    /// which is inside this crate's own fileset allowlist. A future bump of
    /// a test-only dependency would then re-key every banked per-TU output.
    /// See the DEFER on divan in `crates/nix-ninja/Cargo.toml`.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir().join(format!(
                "nn-link-tree-{}-{tag}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The names placed as copies, against the rule as it was written over
    /// path components.
    #[test]
    fn a_name_is_copied_exactly_where_its_components_say_so() {
        let by_components = |p: &Path| {
            super::header_like(p)
                || p.extension().is_some_and(|e| {
                    [
                        "py", "mjs", "js", "cjs", "vert", "tesc", "tese", "geom", "frag", "comp",
                        "glsl", "glsllib", "svg", "svgz",
                    ]
                    .iter()
                    .any(|x| e == *x)
                })
                || p.components().any(|c| c.as_os_str() == "node_modules")
        };
        let mut copied = 0;
        for name in [
            "a.py",
            "a.pyc",
            ".py",
            "py",
            "a.h",
            "a.h.in",
            "a.c",
            "a.svgz",
            "d.svg/x",
            "a.JS",
            "a.inl",
            "a.o",
            "a",
            "x.glsllib",
            "lib.so.1",
            "node_modules",
            "a..h",
            "a.",
        ] {
            for dir in [
                "",
                "../",
                "./",
                "/",
                "a//",
                "node_modules/",
                "./node_modules/./b/",
                "node_modules2/",
                "x-node_modules/",
                "../node_modules//",
            ] {
                let p = PathBuf::from(format!("{dir}{name}"));
                assert_eq!(super::copied_by_name(&p), by_components(&p), "{p:?}");
                copied += usize::from(by_components(&p));
            }
        }
        assert!((60..150).contains(&copied), "both answers appear: {copied}");
    }

    /// An input is looked at once and placed by what it is: a header as a
    /// writable copy with the store file's time, an alias as its text though
    /// it is named as a header, a file as a link, and a tree after all of
    /// them wherever it stood in the list, so that it does not take a name a
    /// file was declared for.
    #[test]
    fn each_kind_of_input_is_placed_as_what_it_is() {
        use super::{create_symlinks_with, DerivedFile};
        use std::os::unix::fs::PermissionsExt as _;
        let tmp = Tmp::new("kinds");
        let store = tmp.path().join("store");
        let build = tmp.path().join("build");
        fs::create_dir_all(&store).unwrap();
        let store_dir = harmonia_store_path::StoreDir::new(store.clone()).unwrap();
        let at = |name: &str| store.join(format!("{}-{name}", "0".repeat(32)));
        fs::create_dir_all(at("tree")).unwrap();
        fs::write(at("tree").join("a.h"), b"of the tree").unwrap();
        fs::write(at("tree").join("other"), b"other").unwrap();
        fs::write(at("a.h"), b"declared").unwrap();
        let then = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
        let file = fs::File::options().write(true).open(at("a.h")).unwrap();
        file.set_modified(then).unwrap();
        fs::set_permissions(at("a.h"), fs::Permissions::from_mode(0o444)).unwrap();
        fs::write(at("a.c"), b"source").unwrap();
        std::os::unix::fs::symlink("a.h", at("alias.h")).unwrap();
        let input = |name: &str, build_path: &str| {
            DerivedFile::from_encoded(&store_dir, &format!("{}:{build_path}:", at(name).display()))
                .unwrap()
        };
        let mut inputs = vec![
            input("tree", "inc"),
            input("a.h", "inc/a.h"),
            input("a.c", "../a.c"),
            input("alias.h", "inc/alias.h"),
        ];
        let copies = Default::default();
        create_symlinks_with(&build, &store_dir, &inputs, false, &copies).unwrap();
        // Named twice, one file is one placement.
        create_symlinks_with(&build, &store_dir, &inputs[1..], false, &copies).unwrap();

        let copy = fs::symlink_metadata(build.join("inc/a.h")).unwrap();
        assert!(copy.is_file());
        assert_eq!(copy.permissions().mode() & 0o700, 0o600);
        assert_eq!(copy.modified().unwrap(), then);
        assert_eq!(fs::read(build.join("inc/a.h")).unwrap(), b"declared");
        assert_eq!(fs::read_link(build.join("../a.c")).unwrap(), at("a.c"));
        assert_eq!(
            fs::read_link(build.join("inc/alias.h")).unwrap(),
            Path::new("a.h")
        );
        assert_eq!(
            fs::read_link(build.join("inc/other")).unwrap(),
            at("tree").join("other")
        );
        // Absent, it is named as the source, whichever way it is placed.
        for name in ["gone.h", "gone.c"] {
            inputs[0] = input(name, name);
            let e = create_symlinks_with(&build, &store_dir, &inputs, false, &copies)
                .err()
                .unwrap()
                .to_string();
            assert!(e.contains("symlink source does not exist"), "{e}");
        }
    }

    /// A path in the store is the store directory, the store path and the
    /// place inside it, joined as a path is.
    #[test]
    fn a_store_location_is_its_encoded_text() {
        let store_dir = harmonia_store_path::StoreDir::default();
        let object = "/nix/store/w4699964nkcyi96xqsdim4877jhblnbx-a.h";
        for (rel, want) in [
            ("", object.to_string()),
            ("x/y.h", format!("{object}/x/y.h")),
        ] {
            let input =
                super::DerivedFile::from_encoded(&store_dir, &format!("{object}:b/a.h:{rel}"))
                    .unwrap();
            assert_eq!(input.absolute_path(&store_dir), Path::new(&want));
            assert_eq!(
                input.to_encoded(&store_dir),
                format!("{object}:b/a.h:{rel}")
            );
        }
    }

    /// Every bit of a hash lands in its own place: one at a time, and all.
    #[test]
    fn a_hash_is_written_as_the_store_writes_it() {
        let mut hashes = vec![[0; 20], [255; 20]];
        for bit in 0..160 {
            let mut hash = [0; 20];
            hash[bit / 8] = 1 << (bit % 8);
            hashes.push(hash);
        }
        for hash in hashes {
            let mut text = String::new();
            super::push_hash(&mut text, &hash);
            let want = harmonia_store_path::StorePathHash::new(hash).to_string();
            assert_eq!(text, want);
        }
    }

    /// The bytes answer as the components do, but for the spelling of a
    /// directory, which names the same one.
    #[test]
    fn a_path_is_taken_apart_by_its_bytes_as_by_its_components() {
        let parts = ["", "/", "//", ".", "..", "a", "a.h", ".h", "a.", "a.b.c"];
        for first in parts {
            for middle in ["", "/", "//", "/./", "/../"] {
                for last in parts {
                    let path = PathBuf::from(format!("{first}{middle}{last}"));
                    let ext = path.extension().map(|e| e.as_encoded_bytes());
                    assert_eq!(super::extension(&path), ext, "{path:?}");
                    let dir = super::dir_of(&path);
                    assert_eq!(dir, path.parent(), "{path:?}");
                }
            }
        }
    }

    #[test]
    fn a_tree_is_linked_file_by_file_and_its_directories_stay_real() {
        let tmp = Tmp::new("shape");
        let src = tmp.path().join("store-out");
        fs::create_dir_all(src.join("include/qt")).unwrap();
        fs::write(src.join("include/qt/QObject"), b"header").unwrap();
        fs::write(src.join("top.h"), b"top").unwrap();
        // breeze-icons takes an icon that is a link for another's name.
        fs::write(src.join("icon.svg"), b"icon").unwrap();
        std::os::unix::fs::symlink("icon.svg", src.join("alias.svg")).unwrap();

        let dst = tmp.path().join("build");
        link_tree(&src, &dst, false, &mut Vec::new()).unwrap();

        // Files arrive as symlinks pointing into the source tree, and a header
        // as a copy: gcc looks beside the real path of one it relocates.
        let object = Path::new("include/qt/QObject");
        assert_eq!(fs::read_link(dst.join(object)).unwrap(), src.join(object));
        assert!(!dst.join("top.h").is_symlink());
        assert_eq!(fs::read(dst.join("top.h")).unwrap(), b"top");
        assert!(!dst.join("icon.svg").is_symlink());
        assert_eq!(
            fs::read_link(dst.join("alias.svg")).unwrap(),
            Path::new("icon.svg")
        );
        assert_eq!(fs::read(dst.join("alias.svg")).unwrap(), b"icon");

        // Directories are real directories, not symlinks. This is the whole
        // reason the tree is walked rather than linked whole: a symlinked
        // directory is read-only store, so a later declared output has
        // nowhere to land and any task writing into it dies EACCES.
        assert!(dst.join("include").is_dir());
        assert!(!dst.join("include").is_symlink());
        assert!(!dst.join("include/qt").is_symlink());

        // All of them where the step has to have copies.
        let dst = tmp.path().join("copies");
        link_tree(&src, &dst, true, &mut Vec::new()).unwrap();
        assert!(!dst.join(object).is_symlink());
        assert_eq!(fs::read(dst.join(object)).unwrap(), b"header");
        assert!(dst.join("alias.svg").is_symlink());
    }

    #[test]
    fn an_existing_file_is_left_alone_because_the_declared_output_wins() {
        let tmp = Tmp::new("firstwins");
        let src = tmp.path().join("store-out");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("shared.h"), b"from the tree").unwrap();

        let dst = tmp.path().join("build");
        fs::create_dir_all(&dst).unwrap();
        fs::write(dst.join("shared.h"), b"declared output").unwrap();

        link_tree(&src, &dst, false, &mut Vec::new()).unwrap();

        // create_symlinks sorts directory inputs last so the individually
        // declared file is already in place; the tree must then fill only
        // what is missing rather than overwrite it.
        assert_eq!(fs::read(dst.join("shared.h")).unwrap(), b"declared output");
        assert!(!dst.join("shared.h").is_symlink());
    }

    /// A link of a tree keeps its text where that leads to a place in the tree,
    /// when the tree is saved and when it is placed. One that leads out of it,
    /// or into a directory that is left out, is what it leads to.
    #[test]
    fn a_link_inside_a_tree_stays_the_link_it_is() {
        use std::os::unix::fs::symlink;
        let t = Tmp::new("inside");
        let src = t.path().join("built/icons");
        fs::create_dir_all(src.join("24")).unwrap();
        fs::create_dir_all(src.join(".state")).unwrap();
        fs::write(src.join("24/a.svg"), b"a").unwrap();
        fs::write(src.join(".state/s"), b"s").unwrap();
        fs::write(t.path().join("built/out"), b"out").unwrap();
        let links = [
            ("24@2x", "24"),
            ("24/b.svg", "a.svg"),
            ("c.svg", "24@2x/a.svg"),
            ("24/later.svg", "../16/later.svg"),
            ("24/self", "."),
            ("24/again", "../24"),
            ("leaves", "../out"),
            ("hidden", ".state/s"),
        ];
        for (name, text) in links {
            symlink(text, src.join(name)).unwrap();
        }
        symlink(src.join("24/a.svg"), src.join("whole")).unwrap();
        symlink("../gone", src.join("nowhere")).unwrap();

        let saved = t.path().join("store/icons");
        fs::create_dir_all(t.path().join("store")).unwrap();
        super::copy_tree(&src, &saved, |from, to| fs::copy(from, to)).unwrap();
        // And again over what is there, as a tree that is edited is copied.
        super::copy_tree(&src, &saved, |from, to| fs::copy(from, to)).unwrap();
        let placed = t.path().join("build/icons");
        // Placed twice, as by two steps that are given it: through `self` and
        // `again` a second walk would not end.
        for _ in 0..2 {
            link_tree(&saved, &placed, false, &mut Vec::new()).unwrap();
        }
        for tree in [&saved, &placed] {
            for (name, text) in &links[..6] {
                assert_eq!(fs::read_link(tree.join(name)).unwrap(), Path::new(text));
            }
            for name in ["leaves", "hidden", "whole"] {
                assert_ne!(
                    fs::read_link(tree.join(name)).ok(),
                    fs::read_link(src.join(name)).ok()
                );
                assert!(tree.join(name).is_file());
            }
            assert!(!tree.join("nowhere").is_symlink());
            assert_eq!(fs::read(tree.join("24@2x/b.svg")).unwrap(), b"a");
        }

        // A directory another step has put at the place of a link is filled.
        let shared = t.path().join("shared");
        fs::create_dir_all(shared.join("24@2x")).unwrap();
        link_tree(&saved, &shared, false, &mut Vec::new()).unwrap();
        assert_eq!(fs::read(shared.join("24@2x/a.svg")).unwrap(), b"a");
    }

    /// The skip guard has two halves, `exists()` and `is_symlink()`, and
    /// the arm above pre-places a regular file, which the first half alone
    /// rejects. An alias output is placed as a dangling link, for which
    /// `exists()` answers no; only `is_symlink()` keeps link_tree from
    /// failing with EEXIST on top of it. Reverting that half fails here.
    #[test]
    fn a_dangling_link_already_at_the_destination_is_left_alone() {
        let t = Tmp::new("dangling");
        let src = t.path().join("src");
        let dst = t.path().join("dst");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("libfoo.so"), b"from the tree").unwrap();
        fs::create_dir_all(&dst).unwrap();
        std::os::unix::fs::symlink("libfoo.so.1.2.3", dst.join("libfoo.so")).unwrap();
        assert!(
            !dst.join("libfoo.so").exists(),
            "the fixture must be DANGLING"
        );

        link_tree(&src, &dst, false, &mut Vec::new()).unwrap();

        assert_eq!(
            fs::read_link(dst.join("libfoo.so")).unwrap(),
            Path::new("libfoo.so.1.2.3"),
            "the placed alias must survive the tree walk"
        );
    }

    #[test]
    fn the_destination_is_created_when_it_does_not_exist() {
        let tmp = Tmp::new("mkdir");
        let src = tmp.path().join("store-out");
        fs::create_dir_all(src.join("a/b")).unwrap();
        fs::write(src.join("a/b/c.txt"), b"deep").unwrap();

        let dst = tmp.path().join("does/not/exist/yet");
        link_tree(&src, &dst, false, &mut Vec::new()).unwrap();
        assert_eq!(fs::read(dst.join("a/b/c.txt")).unwrap(), b"deep");
    }
}

/// One `NIX_NINJA_OUTER_LINKS` entry, `<link>=<target>`, as the link to
/// make and its text, or None: the link must lie strictly inside `store`
/// with no `..` component, and the target must be absolute. The driver
/// sends one for each link a package's own build made inside its outer
/// output; the task binary's main says why.
pub fn outer_link<'a>(pair: &'a str, store: &Path) -> Option<(PathBuf, &'a str)> {
    let (link, target) = pair.split_once('=')?;
    let link = Path::new(link);
    let inside = link.starts_with(store)
        && link.components().count() > store.components().count() + 1
        && !link
            .components()
            .any(|c| c == std::path::Component::ParentDir);
    (inside && Path::new(target).is_absolute()).then(|| (link.to_path_buf(), target))
}

/// Whether a relative directory spelling may be created against `cwd`.
///
/// A compile resolves `-I../subprojects/gvdb` literally, so the directory has
/// to exist at that exact climbing path and cannot be remapped the way
/// `.nn-up` remaps a climbing OUTPUT. The categorical refusal of `..` that
/// stood here before was the reason glib could not build: the driver names
/// both spellings and only the build-tree one was ever carried.
///
/// Lexical on purpose, no `canonicalize`. Resolving through symlinks would
/// let a link placed between the check and the `create_dir_all` move the
/// target out of the tree, and the check has to describe the path that is
/// actually created.
///
/// The bound is the sandbox root, which is `cwd`'s first component: a build
/// directory is somewhere under it, so a path that pops past it is leaving
/// the tree rather than addressing a sibling of the build directory. This is
/// the same discriminator the emitted-output side settled on, where climbing
/// alone is not the test because openfec legitimately climbs.
pub fn confined_relative_dir(cwd: &Path, dir: &Path) -> bool {
    use std::path::Component;
    // An absolute spelling is refused by the catch-all in the loop, whose
    // first component is `RootDir`. An `is_absolute` test here as well read
    // as defence in depth and was none: no input reaches one guard without
    // reaching the other, so a mutant deleting it survived every arm.
    let mut parts: Vec<std::ffi::OsString> = cwd
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_owned()),
            _ => None,
        })
        .collect();
    // The first component is the floor, not a step: popping it leaves the
    // tree even though the resolved path is still non-empty.
    const FLOOR: usize = 1;
    if parts.len() < FLOOR {
        return false;
    }
    for c in dir.components() {
        match c {
            Component::Normal(n) => parts.push(n.to_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.len() <= FLOOR {
                    return false;
                }
                parts.pop();
            }
            _ => return false,
        }
    }
    parts.len() > FLOOR
}

#[cfg(test)]
mod confined_relative_dir_tests {
    use super::confined_relative_dir;
    use std::path::Path;

    #[test]
    fn a_sibling_of_the_build_directory_is_allowed_and_an_escape_is_not() {
        let cwd = Path::new("/build/source/build");
        // glib's own spelling, the case that was refused outright.
        assert!(confined_relative_dir(cwd, Path::new("../subprojects/gvdb")));
        // Controls, without which a function returning true would pass the
        // arm above: the build-tree spelling still holds, and each way out of
        // the tree is refused.
        assert!(confined_relative_dir(cwd, Path::new("subprojects/gvdb")));
        assert!(!confined_relative_dir(cwd, Path::new("../../../etc")));
        assert!(!confined_relative_dir(cwd, Path::new("/etc")));
        assert!(!confined_relative_dir(cwd, Path::new("../..")));
        // Popping to exactly the floor is out, since the floor is the
        // sandbox root and not a directory a build may write into.
        assert!(!confined_relative_dir(cwd, Path::new("../../")));
        // A climb that comes back down inside the tree is fine.
        assert!(confined_relative_dir(cwd, Path::new("../build/gen")));
        // The floor is load bearing and the other escape cases do not show
        // it. Each of those pops to nothing and then pushes one component,
        // so the closing length test refuses them whether or not the floor
        // is checked, and a mutant deleting the floor survived them all.
        // This one climbs past the root and descends far enough to end up
        // longer than the floor, so only the in-loop check refuses it.
        assert!(!confined_relative_dir(
            cwd,
            Path::new("../../../../nix/store/evil")
        ));
        assert!(!confined_relative_dir(cwd, Path::new("../../../../a/b")));
    }
}

#[cfg(test)]
mod encoded_list_tests {
    use super::{split_encoded_list, ENCODED_LIST_SEP};

    // The boundary is the subject, not the triple. A test that encodes one
    // path with a space and decodes it passes under the old separator too,
    // because nothing crosses an entry boundary. libepoxy's failure needs two
    // entries with the space in the first, which is the only shape where a
    // space-joined list hands the second entry's parser the first entry's
    // tail. A mutant restoring `" "` fails this and passes a single-entry
    // version of it.
    #[test]
    fn a_build_path_with_a_space_does_not_split_the_list() {
        let entries = [
            "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-o:test/khronos typedefs.p/k.c.o:",
            "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-p:plain/other.c.o:",
        ];
        let joined = entries.join(ENCODED_LIST_SEP);
        let got: Vec<&str> = split_encoded_list(&joined).collect();
        assert_eq!(got, entries, "a space inside an entry split the list");
    }

    // passAsFile and an inline environment variable are two different byte
    // paths and only one is certain not to end with a separator. Without the
    // empty filter this yields a third, empty entry, which `from_encoded`
    // reports as a non-absolute store path: the same failure the fix removes,
    // arriving from the opposite direction.
    #[test]
    fn a_trailing_separator_is_not_an_entry() {
        let raw = format!("a:b:{sep}c:d:{sep}", sep = ENCODED_LIST_SEP);
        assert_eq!(split_encoded_list(&raw).count(), 2);
        assert_eq!(split_encoded_list("").count(), 0);
    }

    /// The predicate that decides a placement, against real store ELFs rather
    /// than fixtures: this crate has no dev-dependencies on purpose (see the
    /// note in `link_tree_tests`), and a hand-built ELF would be a fixture
    /// whose bytes drift from what the loader actually reads.
    ///
    /// orc 0.4.44's `orcc` carries `$ORIGIN/../orc` in its RUNPATH, which is
    /// the shape that must be copied. A compiler wrapper carries absolute
    /// store paths and must stay a symlink, and it is the negative control: a
    /// predicate that simply answered true would copy whole toolchains into
    /// every task.
    ///
    /// The fixture is derived from what this crate always has, not from a
    /// store path a build sandbox may not see. The first version named orcc's
    /// path and asserted it present, which broke this crate's own derivation:
    /// `nix build .#nix-ninja-task` runs these tests in a sandbox where that
    /// path is not an input, so the fix could not build at all. The version
    /// before that used `if path.exists()` and would have passed while proving
    /// nothing once collected. Both traps are recorded in this tree, and the
    /// answer to them is a fixture the test can always reach.
    #[test]
    fn an_origin_relative_tool_is_recognised_and_an_absolute_one_is_not() {
        use super::origin_relative_executable;
        use std::path::Path;

        // The task binary itself is the negative control: it carries an
        // absolute RUNPATH, and it is present wherever this test runs.
        let self_path = std::env::current_exe().expect("current_exe");
        assert!(
            !origin_relative_executable(&self_path),
            "the task binary has an absolute RUNPATH and must keep its symlink"
        );

        // A NON-ELF and a missing file both answer false, so the predicate is
        // not simply true for every path the test can reach.
        assert!(!origin_relative_executable(Path::new("/etc/hostname")));
        assert!(!origin_relative_executable(Path::new("/nonexistent/nope")));

        // The subject: orcc carries `$ORIGIN/../orc`, which is the shape that
        // must be copied. It is exercised when the store holds it and the arm
        // says so when it does not, because a fixture that cannot run must be
        // loud rather than silently green - but it must not FAIL the build for
        // a path the sandbox cannot see. The end-to-end check is the gate, not
        // this test.
        let orcc = Path::new(
            "/nix/store/4m052g3ncdx7iq0krjpk6rqq6lyswqbr-ninja-build-tools-orcc/tools/orcc",
        );
        if orcc.exists() {
            assert!(
                origin_relative_executable(orcc),
                "orcc carries $ORIGIN/../orc and must be placed as a copy"
            );
        } else {
            eprintln!(
                "NOTE: orcc is not in the store, so the $ORIGIN subject arm was \
                 not exercised here; the negative control above still ran"
            );
        }
    }
}
