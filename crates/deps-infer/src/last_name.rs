//! `Path::file_name` and `Path::extension` without the walk.
//!
//! The library finds a path's last component by parsing it backwards, and the
//! include scan and the step readers ask it of every path they meet: 6.8% of
//! the driver's processor time on qemu's `qemu-img`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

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
    use super::LastName;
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
        }
    }
}
