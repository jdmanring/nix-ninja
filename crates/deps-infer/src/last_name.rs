//! `Path::file_name` and `Path::extension` without the walk.
//!
//! The library finds a path's last component by parsing it backwards, and the
//! include scan and the step readers ask it of every path they meet: 6.8% of
//! the driver's processor time on qemu's `qemu-img`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// `p.starts_with(dir)`, for a `dir` that is absolute and normalized.
///
/// Asked of every header a compile reaches, about the store directory. The
/// two part, or `dir` ends, in the bytes; only where they part at a `/` or a
/// `.` can a longer spelling still mean the same directories.
pub fn under(p: &Path, dir: &Path) -> bool {
    let (p_bytes, d_bytes) = (p.as_os_str().as_bytes(), dir.as_os_str().as_bytes());
    let same = p_bytes
        .iter()
        .zip(d_bytes)
        .take_while(|(a, b)| a == b)
        .count();
    match p_bytes.get(same) {
        None => same == d_bytes.len(),
        Some(b'/') if same == d_bytes.len() => true,
        Some(b'/' | b'.') => p.starts_with(dir),
        Some(_) => same == d_bytes.len() && d_bytes.ends_with(b"/"),
    }
}

/// The name of the object `p` is or lies in, for a `store` that is absolute
/// and normalized: the first component below it.
pub fn object_in<'a>(p: &'a Path, store: &Path) -> Option<&'a OsStr> {
    if !under(p, store) {
        return None;
    }
    let below = p
        .as_os_str()
        .as_bytes()
        .strip_prefix(store.as_os_str().as_bytes())
        .and_then(|b| b.strip_prefix(b"/"));
    let name = below.and_then(|b| b.split(|c| *c == b'/').next());
    match name {
        // A doubled `/` and a `.` are no component.
        None | Some(b"" | b".") => {
            let below = p.strip_prefix(store).ok()?;
            below.components().next().map(|c| c.as_os_str())
        }
        Some(name) => Some(OsStr::from_bytes(name)),
    }
}

pub trait LastName {
    /// `Path::file_name`.
    fn last_name(&self) -> Option<&OsStr>;
    /// `Path::extension`.
    fn last_ext(&self) -> Option<&OsStr>;
}

impl LastName for Path {
    fn last_name(&self) -> Option<&OsStr> {
        let bytes = self.as_os_str().as_bytes();
        let start = memchr::memrchr(b'/', bytes).map_or(0, |i| i + 1);
        match &bytes[start..] {
            // A trailing `/` or `/.` is not the last component; `..` is no name.
            b"" | b"." | b".." => self.file_name(),
            name => Some(OsStr::from_bytes(name)),
        }
    }

    fn last_ext(&self) -> Option<&OsStr> {
        let name = self.last_name()?.as_bytes();
        // A name that starts with its only dot has no extension.
        match memchr::memrchr(b'.', name) {
            None | Some(0) => None,
            Some(dot) => Some(OsStr::from_bytes(&name[dot + 1..])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{object_in, under, LastName};
    use std::path::Path;

    /// Every path of up to seven characters over the ones that decide.
    #[test]
    fn both_answer_as_the_library_does() {
        let mut texts = vec![String::new()];
        for _ in 0..7 {
            let longer = texts
                .iter()
                .flat_map(|t| ["/", ".", "a"].map(|c| format!("{t}{c}")));
            texts = [vec![String::new()], longer.collect()].concat();
        }
        assert!(texts.len() > 3000);
        for text in &texts {
            let p = Path::new(text);
            assert_eq!(p.last_name(), p.file_name(), "{text:?}");
            assert_eq!(p.last_ext(), p.extension(), "{text:?}");
            for dir in ["/", "/a", "/a/a"].map(Path::new) {
                assert_eq!(under(p, dir), p.starts_with(dir), "{text:?} {dir:?}");
                let below = p.strip_prefix(dir).ok();
                let first = below.and_then(|b| b.components().next());
                assert_eq!(
                    object_in(p, dir),
                    first.map(|c| c.as_os_str()),
                    "{text:?} {dir:?}"
                );
            }
        }
    }
}
