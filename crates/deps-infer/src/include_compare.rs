use crate::c_include_parser::lexical_normalize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The difference between two include scans, with paths normalized so the
/// same file spelled two ways lands on one entry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IncludeDifference {
    pub common: Vec<PathBuf>,
    pub regex_only: Vec<PathBuf>,
    pub clang_only: Vec<PathBuf>,
}

/// Compare two include sets. The left side is the regex scanner's answer and
/// the right side is the libclang scanner's answer; this function knows
/// neither scanner, only two path sets.
pub fn compare_include_sets<I, J>(regex: I, clang: J) -> IncludeDifference
where
    I: IntoIterator<Item = PathBuf>,
    J: IntoIterator<Item = PathBuf>,
{
    let regex = normalize_set(regex);
    let clang = normalize_set(clang);

    IncludeDifference {
        common: regex.intersection(&clang).cloned().collect(),
        regex_only: regex.difference(&clang).cloned().collect(),
        clang_only: clang.difference(&regex).cloned().collect(),
    }
}

fn normalize_set<I>(paths: I) -> BTreeSet<PathBuf>
where
    I: IntoIterator<Item = PathBuf>,
{
    paths.into_iter().map(|p| normalize_path(&p)).collect()
}

/// Canonicalize when the file exists so a symlink and its target are one
/// entry; otherwise normalize lexically so a spelled-but-missing generated
/// header still compares consistently.
fn normalize_path(path: &Path) -> PathBuf {
    match std::fs::canonicalize(path) {
        Ok(canonical) => canonical,
        Err(_) => lexical_normalize(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(items: &[&str]) -> Vec<PathBuf> {
        items.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn difference_splits_each_side_and_sorts() {
        let regex = paths(&["/a/b.h", "/a/c.h", "/a/d.h"]);
        let clang = paths(&["/a/c.h", "/a/d.h", "/a/e.h"]);

        let diff = compare_include_sets(regex, clang);

        assert_eq!(diff.common, paths(&["/a/c.h", "/a/d.h"]));
        assert_eq!(diff.regex_only, paths(&["/a/b.h"]));
        assert_eq!(diff.clang_only, paths(&["/a/e.h"]));
    }

    #[test]
    fn equal_sets_have_no_differences() {
        let side = paths(&["/a/one.h", "/a/two.h"]);
        let diff = compare_include_sets(side.clone(), side);
        assert_eq!(diff.common, paths(&["/a/one.h", "/a/two.h"]));
        assert!(diff.regex_only.is_empty());
        assert!(diff.clang_only.is_empty());
    }

    #[test]
    fn lexical_duplicates_collapse() {
        let regex = paths(&["/a/b/../c.h"]);
        let clang = paths(&["/a/c.h"]);
        let diff = compare_include_sets(regex, clang);
        assert_eq!(diff.common, paths(&["/a/c.h"]));
        assert!(diff.regex_only.is_empty());
        assert!(diff.clang_only.is_empty());
    }
}
