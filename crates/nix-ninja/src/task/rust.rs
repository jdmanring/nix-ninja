//! The files of a Rust crate, from its root through its modules.

use super::*;
use deps_infer::last_name::LastName;

/// The crate root a `rustc` or `cbindgen` run reads: its positional `.rs`,
/// past the values of the flags that take one. gstreamer 1.28.9's PTP helper
/// is `rustc ... --crate-name gst_ptp_helper_test ... ../libs/gst/helpers/ptp/main.rs`.
///
/// cbindgen given a source file follows its `mod` declarations exactly as
/// rustc does, and a module it cannot open is skipped, not reported. mesa
/// 26.3.2's `nil.h` edge runs `cbindgen -q ... -- ../src/nouveau/nil/lib.rs`
/// declaring only `lib.rs` and `cbindgen.toml`; in the sandbox it wrote a
/// 15-line header holding no type, and the bindgen edge reading it died
/// `field has incomplete type 'struct nil_descriptor'` (B at `93f5a32`,
/// task `wnhw33n2`). A crate DIRECTORY argument has no root here.
pub fn rust_crate_root(args: &[String]) -> Option<String> {
    const CBINDGEN_TAKES_VALUE: &[&str] = &[
        "-c",
        "--config",
        "-l",
        "--lang",
        "-s",
        "--style",
        "--crate",
        "-o",
        "--output",
        "--lockfile",
        "--metadata",
        "--profile",
        "--depfile",
        "--symfile",
    ];
    const RUSTC_TAKES_VALUE: &[&str] = &[
        "-C",
        "--codegen",
        "--crate-type",
        "--edition",
        "--crate-name",
        "--emit",
        "--extern",
        "--cfg",
        "--check-cfg",
        "-L",
        "-l",
        "--target",
        "-o",
        "--out-dir",
        "--cap-lints",
        "-A",
        "-W",
        "-D",
        "-F",
        "--color",
        "--error-format",
        "--json",
        "--sysroot",
        "--print",
        "--explain",
        "--crate-attr",
        "-Z",
    ];
    let (at, takes_value) = args.iter().enumerate().find_map(|(i, a)| {
        match Path::new(a).last_name().and_then(|n| n.to_str()) {
            Some("rustc") => Some((i, RUSTC_TAKES_VALUE)),
            Some("cbindgen") => Some((i, CBINDGEN_TAKES_VALUE)),
            _ => None,
        }
    })?;
    let mut it = args[at + 1..].iter();
    let mut root = None;
    while let Some(a) = it.next() {
        match a.as_str() {
            t if ends_command(t) => break,
            f if takes_value.contains(&f) => {
                it.next();
            }
            s if s.ends_with(".rs") && !s.starts_with('-') => root = Some(s.to_string()),
            _ => {}
        }
    }
    root
}

/// The files a crate's module tree names, read from its root by rustc's own
/// lookup: `mod name;` is `<dir>/name.rs` or `<dir>/name/mod.rs`, where
/// `<dir>` is the file's directory for the root or a `mod.rs` and
/// `<dir>/<stem>` otherwise; a `path = "p"` attribute (`#[path]` or inside
/// `#[cfg_attr]`, on the declaration's line or the lines before) names the
/// file beside the declaring one, and a `cfg_attr` one leaves the default
/// files carried too, since its condition is not evaluated here;
/// `include!`, `include_str!` and
/// `include_bytes!` literals name files beside it. rustc reads every one
/// (cbindgen too, `rust_crate_root`) and no edge declares them: the PTP helper's task died `file not found for
/// module` for `log`, `args` and `clock` (B, task `wc04xqpa`). Lexical, so a
/// module behind a `cfg` is carried anyway, over-declaring as the include
/// walk does; an attribute spanning lines is not read. The root itself is
/// not returned.
///
/// The file system is behind `read` and `exists`, so a file another edge
/// produces is read from its realised copy and counts as present before it
/// is placed. mesa 26.3.2 generates `src/nouveau/headers/lib.rs`, whose 168
/// `mod nvh_*;` files bindgen edges produce; read from disk, the unplaced
/// root named none of them and the task died `file not found for module
/// nvh_hwref_gp100_mmu` (B, task `crhhhxmq`).
pub fn rust_module_files(
    root: &Path,
    read: &mut dyn FnMut(&Path) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    const LIMIT: usize = 10_000;
    let mut out: Vec<PathBuf> = Vec::new();
    // Keyed by the resolved spelling: a cycle through a climb
    // (`include!("../x/a.rs")` from `x/a.rs`) is one file, not one per turn.
    let mut seen: HashSet<PathBuf> = HashSet::from_iter([resolved_lexical(root)]);
    let mut queue: Vec<(PathBuf, bool)> = vec![(root.to_path_buf(), true)];
    let literal = |s: &str| s.split('"').nth(1).map(str::to_string);
    while let Some((file, owns_dir)) = queue.pop() {
        let Some(text) = read(&file) else {
            continue;
        };
        let Some(dir) = file.parent().map(Path::to_path_buf) else {
            continue;
        };
        let mod_dir = if owns_dir || file.last_name().is_some_and(|n| n == "mod.rs") {
            dir.clone()
        } else {
            dir.join(file.file_stem().unwrap_or_default())
        };
        // The path, and whether a `cfg_attr` condition decides it.
        let mut path_attr: Option<(String, bool)> = None;
        // Inline modules open at this point, each with the brace depth its
        // body opened at: `mod gen { mod clone; }` in the crate root is
        // `gen/clone.rs` (syn 2.0.87, which mesa 26.3.2 builds; its task died
        // `file not found for module clone`, B, task `svmvwkka`).
        let mut depth: i32 = 0;
        let mut inline: Vec<(String, i32)> = Vec::new();
        for line in text.lines() {
            let mut t = line.trim();
            if t.starts_with("//") {
                continue;
            }
            let depth_before = depth;
            depth += rust_line_brace_delta(t);
            let base = inline.iter().fold(mod_dir.clone(), |d, (n, _)| d.join(n));
            let mut found: Vec<(PathBuf, bool)> = Vec::new();
            for mac in ["include!(", "include_str!(", "include_bytes!("] {
                if let Some(lit) = t.split_once(mac).and_then(|(_, r)| literal(r)) {
                    found.push((dir.join(lit), false));
                }
            }
            // Leading attributes: a `path` value is kept for the declaration,
            // which may follow on this line or a later one.
            while let Some((attr, rest)) = t.strip_prefix("#[").and_then(|a| a.split_once(']')) {
                if let Some(p) = attr_path_value(attr) {
                    path_attr = Some((p, attr.trim_start().starts_with("cfg_attr")));
                }
                t = rest.trim_start();
            }
            if t.is_empty() || t.starts_with("#[") {
                continue;
            }
            let decl = t
                .strip_prefix("pub")
                .map(|r| match r.trim_start().strip_prefix('(') {
                    Some(v) => v.split_once(')').map_or("", |(_, r)| r),
                    None => r,
                })
                .unwrap_or(t)
                .trim_start();
            if let Some(rest) = decl.strip_prefix("mod ") {
                let rest = rest.trim_start();
                let n = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                if n > 0 && rest[n..].trim_start().starts_with(';') {
                    let name = &rest[..n];
                    // A `cfg_attr` path is taken only when its condition
                    // holds, so the default files are read otherwise. Inside
                    // an inline module a path is relative to that module's
                    // directory.
                    let default = match path_attr.take() {
                        Some((p, conditional)) => {
                            let at = if inline.is_empty() { &dir } else { &base };
                            found.push((at.join(p), true));
                            conditional
                        }
                        None => true,
                    };
                    if default {
                        found.push((base.join(format!("{name}.rs")), false));
                        found.push((base.join(name).join("mod.rs"), false));
                    }
                } else if n > 0 && rest[n..].trim_start().starts_with('{') {
                    inline.push((rest[..n].to_string(), depth_before));
                }
            }
            while inline.last().is_some_and(|(_, d)| depth <= *d) {
                inline.pop();
            }
            path_attr = None;
            for (c, owns) in found {
                if out.len() < LIMIT && exists(&c) && seen.insert(resolved_lexical(&c)) {
                    out.push(c.clone());
                    queue.push((c, owns));
                }
            }
        }
    }
    out
}

/// The change in brace depth one line of Rust makes, counting braces outside
/// string literals, `'{'`/`'}'` char literals and a trailing `//` comment.
/// Lexical, like the walk that uses it.
pub(super) fn rust_line_brace_delta(line: &str) -> i32 {
    let line = line.replace("'{'", "").replace("'}'", "");
    let (mut delta, mut in_str, mut prev) = (0i32, false, '\0');
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if prev != '\\' => in_str = !in_str,
            '/' if !in_str && chars.peek() == Some(&'/') => break,
            '{' if !in_str => delta += 1,
            '}' if !in_str => delta -= 1,
            _ => {}
        }
        prev = if prev == '\\' && c == '\\' { '\0' } else { c };
    }
    delta
}

/// The literal a `path = "..."` item in an attribute's text assigns:
/// `path = "x.rs"` or `cfg_attr(feature = "f", path = "x.rs")`.
pub(super) fn attr_path_value(attr: &str) -> Option<String> {
    let mut rest = attr;
    while let Some(i) = rest.find("path") {
        let before = rest[..i].chars().next_back();
        let after = rest[i + 4..].trim_start();
        rest = &rest[i + 4..];
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        if let Some(v) = after.strip_prefix('=').map(str::trim_start) {
            if let Some(v) = v.strip_prefix('"') {
                return v.split_once('"').map(|(lit, _)| lit.to_string());
            }
        }
    }
    None
}
