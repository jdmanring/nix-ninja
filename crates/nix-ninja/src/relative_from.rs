use deps_infer::c_include_parser::is_plain;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Component, Path, PathBuf};

/// Construct a relative path from a provided base directory path to the
/// provided path.
pub fn relative_from(path: &Path, base: &Path) -> Option<PathBuf> {
    if path.is_absolute() != base.is_absolute() {
        if path.is_absolute() {
            Some(PathBuf::from(path))
        } else {
            None
        }
    } else if is_plain(path) && is_plain(base) {
        Some(relative_plain(path, base))
    } else {
        by_components(path, base)
    }
}

/// `relative_from` for two paths spelled as their components are, so what is
/// left of each past the part they share is read off its bytes.
fn relative_plain(path: &Path, base: &Path) -> PathBuf {
    let (path, base) = (path.as_os_str().as_bytes(), base.as_os_str().as_bytes());
    let same = path.iter().zip(base).take_while(|(a, b)| a == b).count();
    let ends = |b: &[u8]| b.get(same).is_none_or(|c| *c == b'/');
    let shared = match ends(path) && ends(base) {
        true => same,
        false => path[..same].iter().rposition(|c| *c == b'/').unwrap_or(0),
    };
    let past = |b: &[u8]| shared + usize::from(b.get(shared) == Some(&b'/'));
    let (down, up) = (&path[past(path)..], &base[past(base)..]);
    let climbs = match up {
        [] => 0,
        _ => 1 + up.iter().filter(|c| **c == b'/').count(),
    };
    let mut out = b"../".repeat(climbs);
    out.extend_from_slice(down);
    if down.is_empty() {
        out.pop();
    }
    OsString::from_vec(out).into()
}

fn by_components(path: &Path, base: &Path) -> Option<PathBuf> {
    let mut ita = path.components();
    let mut itb = base.components();
    let mut comps: Vec<Component> = vec![];
    loop {
        match (ita.next(), itb.next()) {
            (None, None) => break,
            (Some(a), None) => {
                comps.push(a);
                comps.extend(ita.by_ref());
                break;
            }
            (None, _) => comps.push(Component::ParentDir),
            (Some(a), Some(b)) if comps.is_empty() && a == b => (),
            (Some(a), Some(Component::CurDir)) => comps.push(a),
            (Some(_), Some(Component::ParentDir)) => return None,
            (Some(a), Some(_)) => {
                comps.push(Component::ParentDir);
                for _ in itb {
                    comps.push(Component::ParentDir);
                }
                comps.push(a);
                comps.extend(ita.by_ref());
                break;
            }
        }
    }
    Some(comps.iter().map(|c| c.as_os_str()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pair of paths of up to four characters, and of longer ones made
    /// of names that begin alike, with and without a root.
    #[test]
    fn plain_paths_are_compared_as_their_components_are() {
        let mut paths = vec![String::new()];
        for from in 0..85 {
            for c in ["/", ".", "a", "b"] {
                paths.push(format!("{}{c}", paths[from]));
            }
        }
        for i in 0..4usize.pow(4) {
            let name = |n: u32| ["", "a", "ab", "b.c"][i / 4usize.pow(n) % 4];
            let names: Vec<&str> = (0..4).map(name).filter(|n| !n.is_empty()).collect();
            paths.push(names.join("/"));
            paths.push(format!("/{}", names.join("/")));
        }
        let mut plain = 0;
        for a in &paths {
            for b in &paths {
                let (a, b) = (Path::new(a), Path::new(b));
                if a.is_absolute() != b.is_absolute() {
                    continue;
                }
                let bytes = |p: Option<PathBuf>| p.map(PathBuf::into_os_string);
                let (got, want) = (relative_from(a, b), by_components(a, b));
                assert_eq!(bytes(got), bytes(want), "{a:?} from {b:?}");
                plain += usize::from(is_plain(a) && is_plain(b));
            }
        }
        assert!(plain > 50_000, "{plain}");
    }
}
