//! The files a sassc run reaches through its imports.

use super::*;
use deps_infer::last_name::LastName;

/// A SASSC RUN READS ITS OWN `@import` TARGETS. Same family as the flatc
/// `include` reader: the edge declares the top stylesheet and libsass opens
/// the partials it imports. gtk 3.24.52's theme edge
/// `sassc -a -M -t compact ../gtk/theme/HighContrast/gtk-contained.scss ...`
/// died `File to import not found or unreadable: colors-hc` in the sandbox:
/// `_colors-hc.scss` sits beside the includer and no edge declares it.
/// Load roots are `-I`/`--load-path` in separated and attached spellings
/// (separated first, so a root never falls through to the positional
/// branch), each split on `:` as libsass's `collect_include_paths` does.
/// Only the arguments after the `sassc` token are read, so a token of a
/// command chained before it is neither a root nor a source. The sources are
/// sassc's INPUT, its first positional argument whatever its extension
/// (libsass compiles a `.css` or extensionless input too), plus any other
/// positional `.scss`/`.sass`; the OUTPUT, the second positional, is not.
/// `-t`, `-P` and `-p` take a value, which is skipped so it never reads as a
/// source.
pub(super) fn sassc_invocation(args: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    let at = args
        .iter()
        .position(|a| a.rsplit('/').next() == Some("sassc"))?;
    const VALUE_OPTS: [&str; 6] = ["-t", "--style", "-P", "--plugin-path", "-p", "--precision"];
    let (mut files, mut incs) = (Vec::new(), Vec::new());
    let mut roots = |v: &str| {
        incs.extend(v.split(':').filter(|r| !r.is_empty()).map(str::to_string));
    };
    let mut positional = 0;
    let mut it = args[at + 1..].iter();
    while let Some(a) = it.next() {
        if a == "-I" || a == "--load-path" {
            if let Some(v) = it.next() {
                roots(v);
            }
        } else if let Some(v) = a.strip_prefix("--load-path=") {
            roots(v);
        } else if let Some(v) = a.strip_prefix("-I") {
            roots(v);
        } else if VALUE_OPTS.contains(&a.as_str()) {
            it.next();
        } else if !a.starts_with('-') {
            // DEFER(a package passing a `-`-led source after `--`): getopt's
            // `--` is not honored, so `sassc -- -x.scss out.css` reads the
            // output in place of `-x.scss`, whose imports go undeclared and
            // fail loudly `File to import not found`.
            positional += 1;
            if positional == 1 || a.ends_with(".scss") || a.ends_with(".sass") {
                files.push(a.clone());
            }
        }
    }
    if files.is_empty() {
        return None;
    }
    Some((incs, files))
}

/// The names a stylesheet's `@import` directives load, as libsass parses
/// them: comments removed, one directive may list several comma-separated
/// names and span lines, and the indented syntax writes a name unquoted
/// with no `;`. A plain-CSS import loads nothing and is skipped, as
/// libsass's `import_url` treats it: a `url(...)` argument, a name ending
/// `.css`, a protocol or `//` name, or a quoted name followed by a media
/// query.
pub(super) fn sassc_import_names(text: &str) -> Vec<String> {
    // Comments out, strings and `url(...)` kept: `//` inside a quoted name,
    // inside a `url(...)` (a protocol-relative `url(//host/x.css)`) or after
    // a `:` (an unquoted `http://...`) is not a comment.
    let mut clean = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            clean.push(c);
            if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            clean.push(c);
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut prev = ' ';
            for d in chars.by_ref() {
                if prev == '*' && d == '/' {
                    break;
                }
                prev = d;
            }
            clean.push(' ');
        } else if c == '(' && clean.ends_with("url") {
            // Copied whole to its `)`, a quoted `)` inside it included.
            clean.push(c);
            let mut q: Option<char> = None;
            for d in chars.by_ref() {
                clean.push(d);
                match q {
                    Some(open) if d == open => q = None,
                    Some(_) => {}
                    None if d == '"' || d == '\'' => q = Some(d),
                    None if d == ')' => break,
                    None => {}
                }
            }
        } else if c == '/' && chars.peek() == Some(&'/') && !clean.ends_with(':') {
            for d in chars.by_ref() {
                if d == '\n' {
                    clean.push('\n');
                    break;
                }
            }
        } else {
            clean.push(c);
        }
    }
    let mut out = Vec::new();
    let mut rest = clean.as_str();
    while let Some(at) = rest.find("@import") {
        rest = &rest[at + "@import".len()..];
        if !rest.starts_with(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
            continue;
        }
        // The directive ends at `;`, or at a newline after a name when no
        // `,` closes that line or opens the next (the indented syntax has no
        // `;`; `@import "a"\n  , "b";` is one directive to libsass).
        let mut end = rest.len();
        let mut q: Option<char> = None;
        for (i, c) in rest.char_indices() {
            match q {
                Some(open) if c == open => q = None,
                Some(_) => {}
                None if c == '"' || c == '\'' => q = Some(c),
                None if c == ';' => {
                    end = i;
                    break;
                }
                None if c == '\n' && {
                    let before = rest[..i].trim();
                    !before.is_empty()
                        && !before.ends_with(',')
                        && !rest[i..].trim_start().starts_with(',')
                } =>
                {
                    end = i;
                    break;
                }
                None => {}
            }
        }
        let directive = &rest[..end];
        rest = &rest[end..];
        for item in sassc_split_commas(directive) {
            let item = item.trim();
            let name = match item.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let inner = &item[1..];
                    let Some(close) = inner.find(q) else { continue };
                    if !inner[close + 1..].trim().is_empty() {
                        continue; // a media query: a plain-CSS import
                    }
                    &inner[..close]
                }
                Some(_) => item.split_whitespace().next().unwrap_or(""),
                None => continue,
            };
            // DEFER(a package whose @import interpolates, `@import "#{$n}"`):
            // the name needs Sass evaluation, so it is skipped and the task
            // fails loudly `File to import not found`, never silently.
            if name.is_empty()
                || name.contains("#{")
                || name.starts_with("url(")
                || name.ends_with(".css")
                || name.starts_with("//")
                || name.contains("://")
            {
                continue;
            }
            out.push(name.to_string());
        }
    }
    out
}

/// Split an `@import` argument list on commas outside quotes and parens.
pub(super) fn sassc_split_commas(s: &str) -> Vec<&str> {
    let (mut out, mut start, mut depth, mut q) = (Vec::new(), 0, 0i32, None::<char>);
    for (i, c) in s.char_indices() {
        match q {
            Some(open) if c == open => q = None,
            Some(_) => {}
            None => match c {
                '"' | '\'' => q = Some(c),
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    out.push(&s[start..i]);
                    start = i + 1;
                }
                _ => {}
            },
        }
    }
    out.push(&s[start..]);
    out
}

/// The files libsass's `resolve_includes` finds for one import name in one
/// root, in its order: the name as given, `_name`, `_name.<ext>`,
/// `name.<ext>`, and only when none exists and the name carries no
/// extension, `name/_index.<ext>` and `name/index.<ext>`. libsass keeps
/// EVERY match in the root (it reports two as ambiguous), so all are
/// returned and the extension order cannot change the answer. Joins are
/// LEXICAL, as libsass's `join_paths` is, so `../Adwaita/drawing` from
/// `../gtk/theme/HighContrast` reads `../gtk/theme/Adwaita/_drawing.scss`.
pub(super) fn sassc_resolve_in(
    root: &Path,
    name: &str,
    on_disk: &dyn Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    const EXTS: [&str; 3] = [".scss", ".sass", ".css"];
    let p = lexical_join(root, Path::new(name));
    let (Some(dir), Some(base)) = (p.parent(), p.last_name().and_then(|b| b.to_str())) else {
        return Vec::new();
    };
    let mut cands = vec![p.clone(), dir.join(format!("_{base}"))];
    cands.extend(EXTS.iter().map(|e| dir.join(format!("_{base}{e}"))));
    cands.extend(EXTS.iter().map(|e| dir.join(format!("{base}{e}"))));
    let mut found: Vec<PathBuf> = cands.into_iter().filter(|c| on_disk(c)).collect();
    if found.is_empty() && !EXTS.iter().any(|e| base.ends_with(e)) {
        let idx = EXTS
            .iter()
            .map(|e| p.join(format!("_index{e}")))
            .chain(EXTS.iter().map(|e| p.join(format!("index{e}"))));
        found.extend(idx.filter(|c| on_disk(c)));
    }
    found
}

/// The closure of files a sassc run opens through `@import`. RESOLUTION
/// ORDER IS libsass's (`Context::find_includes`): the importing file's own
/// directory, then each load root in the order given, stopping at the first
/// root with a match; the working directory is NOT a root (Sass 3.4 dropped
/// it). The roots are the command's own: sassc also appends `$SASS_PATH`,
/// which no task receives (it is not forwarded), so a build that sets it
/// fails `File to import not found` whatever this declares.
/// DEFER(a package whose build exports SASS_PATH): forward it to sassc tasks
/// as a command-scoped key and read its roots here.
/// Spellings are relative to the post-`cd` cwd, which
/// `referenced_file_rel` rebases once. `seen` is keyed by `resolved_lexical`
/// (never canonically): `sassc_resolve_in` joins each import lexically, so a
/// cycle spelled through a climb comes back as the file's one spelling,
/// except where it climbs past the root, which only the key's clamp stops.
/// Two spellings linked to one store file are both carried.
pub(super) fn sassc_referenced_paths(
    build_dir: &Path,
    cd_dir: &Path,
    incs: &[String],
    files: &[String],
) -> Vec<String> {
    static NAMES: FileMemo<Vec<String>> = FileMemo::new();
    let root = build_dir.join(cd_dir);
    let abs = |p: &Path| {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            root.join(p)
        }
    };
    let on_disk = |p: &Path| abs(p).is_file();
    let mut queue: Vec<PathBuf> = files
        .iter()
        .map(PathBuf::from)
        .filter(|p| on_disk(p))
        .collect();
    let mut seen: rustc_hash::FxHashSet<PathBuf> =
        queue.iter().map(|p| resolved_lexical(&abs(p))).collect();
    let mut out: Vec<String> = Vec::new();
    while let Some(doc) = queue.pop() {
        let Ok(names) = NAMES.get(abs(&doc), |t| sassc_import_names(&t)) else {
            continue;
        };
        let doc_dir = doc.parent().unwrap_or(Path::new("")).to_path_buf();
        for name in names.iter() {
            let found = std::iter::once(doc_dir.clone())
                .chain(incs.iter().map(PathBuf::from))
                .map(|r| sassc_resolve_in(&r, name, &on_disk))
                .find(|f| !f.is_empty())
                .unwrap_or_default();
            for spelled in found {
                if seen.insert(resolved_lexical(&abs(&spelled))) {
                    out.push(spelled.to_string_lossy().into_owned());
                    queue.push(spelled);
                }
            }
        }
    }
    out
}
