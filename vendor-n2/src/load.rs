//! Graph loading: runs .ninja parsing and constructs the build graph from it.

use crate::{
    canon::{canonicalize_path, to_owned_canon_path},
    db,
    eval::{self, EvalPart, EvalString},
    graph::{self, FileId, RspFile},
    parse::{self, Statement},
    scanner,
    smallmap::SmallMap,
    trace,
};
use anyhow::{anyhow, bail};
use std::collections::HashMap;
use std::path::PathBuf;
use std::{borrow::Cow, path::Path};

/// A variable lookup environment for magic $in/$out variables.
struct BuildImplicitVars<'a> {
    graph: &'a graph::Graph,
    build: &'a graph::Build,
    // ${rspfile} is available inside `command` in real ninja; it was
    // absent here, so commands like `--definitions ${rspfile}` (GN
    // emits these for every action) silently lost the argument.
    rspfile_path: Option<String>,
    /// Shell-escape `$in`/`$out` expansions. Ninja does this for `command`
    /// alone (`EdgeEnv::kShellEscape` in `Edge::EvaluateCommand`); every
    /// other binding, `description` and `depfile` among them, reads the
    /// names bare (`kDoNotEscape`).
    shell_escape: bool,
}
impl<'a> BuildImplicitVars<'a> {
    fn file_list(&self, ids: &[FileId], sep: char) -> String {
        let names = ids.iter().map(|&id| self.graph.file(id).name.len() + 1);
        let mut out = String::with_capacity(names.sum());
        for &id in ids {
            if !out.is_empty() {
                out.push(sep);
            }
            if self.shell_escape {
                shell_escape_into(&self.graph.file(id).name, &mut out);
            } else {
                out.push_str(&self.graph.file(id).name);
            }
        }
        out
    }
}

/// Whether a byte can reach a POSIX shell unquoted. The set is ninja's own
/// `IsKnownShellSafeCharacter` (src/util.cc): alphanumerics and `_+-./`.
const SHELL_SAFE: [bool; 256] = {
    let mut safe = [false; 256];
    let mut b = 0;
    while b < 256 {
        safe[b] = (b as u8).is_ascii_alphanumeric()
            || matches!(b as u8, b'_' | b'+' | b'-' | b'.' | b'/');
        b += 1;
    }
    safe
};

/// Append `path` to `out` the way ninja's `GetShellEscapedString` does: a
/// path made only of safe characters is appended bare; anything else is
/// wrapped in single quotes with each embedded quote spelled `'\''`.
///
/// Ninja escapes `$in` and `$out` when it evaluates `command` (the
/// `kShellEscape` `EdgeEnv` in `Edge::EvaluateCommand`), so a build path
/// containing a space or a quote reaches the shell as one argument. This
/// expansion appended the raw name, and a meson target directory named
/// after its target (`test/khronos typedefs.p/`, libepoxy 1.5.10) split
/// `-o test/khronos typedefs.p/x.o` into two arguments at the shell.
fn shell_escape_into(path: &str, out: &mut String) {
    if path.bytes().all(|b| SHELL_SAFE[usize::from(b)]) {
        out.push_str(path);
        return;
    }
    out.push('\'');
    for ch in path.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
}

impl<'a> eval::Env for BuildImplicitVars<'a> {
    fn get_var(&self, var: &str) -> Option<EvalString<Cow<str>>> {
        let string_to_evalstring =
            |s: String| Some(EvalString::new(vec![EvalPart::Literal(Cow::Owned(s))]));
        match var {
            "in" => string_to_evalstring(self.file_list(self.build.explicit_ins(), ' ')),
            "in_newline" => string_to_evalstring(self.file_list(self.build.explicit_ins(), '\n')),
            "out" => string_to_evalstring(self.file_list(self.build.explicit_outs(), ' ')),
            "out_newline" => string_to_evalstring(self.file_list(self.build.explicit_outs(), '\n')),
            "rspfile" => self.rspfile_path.clone().and_then(string_to_evalstring),
            _ => None,
        }
    }
}

/// Internal state used while loading.
#[derive(Default)]
pub struct Loader {
    pub graph: graph::Graph,
    /// Public for the same reason as `pools` below: nix-ninja drives the
    /// Loader directly, and with no target named it builds these, as ninja
    /// does.
    pub default: Vec<FileId>,
    /// rule name -> list of (key, val)
    rules: HashMap<String, SmallMap<String, eval::EvalString<String>>>,
    /// Public like `graph` above it: a consumer driving the Loader directly,
    /// rather than through `read()`, still needs the pool depths. nix-ninja
    /// does exactly that - `read()` also opens a .n2_db it has no use for -
    /// and without this the parsed `pool` statements are unreachable, so
    /// every declared per-edge concurrency limit is silently dropped.
    pub pools: SmallMap<String, usize>,
    builddir: Option<String>,
    /// Every file an `include` or `subninja` read, with what it was just
    /// before: a caller that parsed early asks whether one changed since.
    pub included: Vec<(PathBuf, Option<std::fs::Metadata>)>,
    /// Where `evaluate_path` expands a path, kept from one to the next.
    path: String,
}

/// The scope an edge is evaluated in: the innermost bindings first, then
/// the files that pulled this one in. Built per statement rather than held,
/// because the borrows are of parsers on the recursion stack.
fn chain<'a>(front: &[&'a dyn eval::Env], rest: &[&'a dyn eval::Env]) -> Vec<&'a dyn eval::Env> {
    let mut envs: Vec<&'a dyn eval::Env> = Vec::with_capacity(front.len() + rest.len());
    envs.extend_from_slice(front);
    envs.extend_from_slice(rest);
    envs
}

impl Loader {
    pub fn new() -> Self {
        let mut loader = Loader::default();

        loader.rules.insert("phony".to_owned(), SmallMap::default());

        loader
    }

    /// The FileId of a path as the manifest spells it.
    fn evaluate_path(&mut self, path: EvalString<&str>, envs: &[&dyn eval::Env]) -> FileId {
        // Perf: this is called while parsing build.ninja files.  We go to
        // some effort to avoid allocating in the common case of a path that
        // refers to a file that is already known.
        self.path.clear();
        path.evaluate_into(&mut self.path, envs);
        canonicalize_path(&mut self.path);
        match self.graph.files.lookup(&self.path) {
            Some(id) => id,
            None => self.graph.files.id_from_canonical(self.path.clone()),
        }
    }

    fn evaluate_paths(
        &mut self,
        paths: Vec<EvalString<&str>>,
        envs: &[&dyn eval::Env],
    ) -> Vec<FileId> {
        paths
            .into_iter()
            .map(|path| self.evaluate_path(path, envs))
            .collect()
    }

    fn add_build(
        &mut self,
        filename: std::sync::Arc<PathBuf>,
        env: &[&dyn eval::Env],
        b: parse::Build,
        order_only: &mut Vec<FileId>,
    ) -> anyhow::Result<()> {
        let mut ids = self.evaluate_paths(b.ins, &chain(&[&b.vars], env));
        let at = b.explicit_ins + b.implicit_ins;
        if b.order_only_again {
            ids.splice(at..at, order_only.iter().copied());
        } else if b.order_only_ins > 0 {
            order_only.clear();
            order_only.extend_from_slice(&ids[at..at + b.order_only_ins]);
        }
        let ins = graph::BuildIns {
            ids,
            explicit: b.explicit_ins,
            implicit: b.implicit_ins,
            order_only: b.order_only_ins,
            // validation is implied by the other counts
        };
        let outs = graph::BuildOuts {
            ids: self.evaluate_paths(b.outs, &chain(&[&b.vars], env)),
            explicit: b.explicit_outs,
        };
        let mut build = graph::Build::new(
            graph::FileLoc {
                filename,
                line: b.line,
            },
            ins,
            outs,
        );

        let rule = match self.rules.get(b.rule) {
            Some(r) => r,
            None => bail!("unknown rule {:?}", b.rule),
        };

        // Resolve the rspfile path FIRST, with rspfile itself out of
        // scope, so ${rspfile} can then be bound while evaluating
        // `command` - matching ninja, where commands reference it.
        let pre_vars = BuildImplicitVars {
            graph: &self.graph,
            build: &build,
            rspfile_path: None,
            shell_escape: false,
        };
        let build_vars = &b.vars;
        let pre_lookup = |key: &str| -> Option<String> {
            Some(match build_vars.get(key) {
                Some(val) => val.evaluate(env),
                None => rule
                    .get(key)?
                    .evaluate(&chain(&[&pre_vars, build_vars], env)),
            })
        };
        let rspfile_path_early = pre_lookup("rspfile");

        let implicit_vars = BuildImplicitVars {
            graph: &self.graph,
            build: &build,
            rspfile_path: rspfile_path_early.clone(),
            shell_escape: false,
        };
        // `command` is the one binding whose expansion reaches a shell, so
        // it is the one where `$in`/`$out` are quoted, as ninja quotes them.
        let command_vars = BuildImplicitVars {
            graph: &self.graph,
            build: &build,
            rspfile_path: rspfile_path_early,
            shell_escape: true,
        };

        let lookup_with = |vars: &BuildImplicitVars, key: &str| -> Option<String> {
            // Look up `key = ...` binding in build and rule block.
            // See "Variable scope" in the design notes.
            Some(match build_vars.get(key) {
                Some(val) => val.evaluate(env),
                None => rule.get(key)?.evaluate(&chain(&[vars, build_vars], env)),
            })
        };
        let lookup = |key: &str| lookup_with(&implicit_vars, key);

        let cmdline = lookup_with(&command_vars, "command");
        let desc = lookup("description");
        let depfile = lookup("depfile");
        let deps = match lookup("deps").as_deref() {
            None => None,
            Some("gcc") => Some("gcc".to_string()),
            Some("msvc") => Some("msvc".to_string()),
            Some(other) => bail!("invalid deps attribute {:?}", other),
        };
        let pool = lookup("pool");

        let rspfile_path = lookup("rspfile");
        let rspfile_content = lookup("rspfile_content");
        let rspfile = match (rspfile_path, rspfile_content) {
            (None, None) => None,
            (Some(path), Some(content)) => Some(RspFile {
                path: std::path::PathBuf::from(path),
                content,
            }),
            _ => bail!("rspfile and rspfile_content need to be both specified"),
        };
        let hide_success = lookup("hide_success").is_some();
        let hide_progress = lookup("hide_progress").is_some();
        let restat = lookup("restat").is_some_and(|v| !v.is_empty());

        build.cmdline = cmdline;
        build.desc = desc;
        build.depfile = depfile;
        build.deps = deps;
        build.rspfile = rspfile;
        build.pool = pool;
        build.hide_success = hide_success;
        build.hide_progress = hide_progress;
        build.restat = restat;

        self.graph.add_build(build)
    }

    fn read_file(&mut self, id: FileId, inherited: &[&dyn eval::Env]) -> anyhow::Result<()> {
        let path = self.graph.file(id).path().to_path_buf();
        self.included
            .push((path.clone(), std::fs::metadata(&path).ok()));
        let bytes = match trace::scope("read file", || scanner::read_file_with_nul(&path)) {
            Ok(b) => b,
            Err(e) => bail!("read {}: {}", path.display(), e),
        };
        self.parse_with(path, &bytes, inherited)
    }

    fn evaluate_and_read_file(
        &mut self,
        file: EvalString<&str>,
        envs: &[&dyn eval::Env],
    ) -> anyhow::Result<()> {
        let evaluated = self.evaluate_path(file, envs);
        self.read_file(evaluated, envs)
    }

    pub fn parse(&mut self, path: PathBuf, text: &str) -> anyhow::Result<()> {
        self.parse_with(path, text, &[])
    }

    /// AN EDGE COULD NOT SEE A VARIABLE DEFINED IN ANOTHER FILE, and it is
    /// the file holding the BUILD STATEMENT that decides rather than the
    /// keyword that pulled the file in. Each included file was parsed by a
    /// fresh `Parser` whose vars start empty, so gyp - which keeps `cc = ...`
    /// in the root and emits a subninja per target - expanded `$cc` to
    /// nothing in every compile edge, and the empty argv[0] surfaced as
    /// `Failed to find -MMD: cannot find binary path`, 513 times in one
    /// package. CMake is untouched by the same defect only because it keeps
    /// its build statements in the root file.
    ///
    /// `inherited` is the enclosing files' bindings, innermost first. The
    /// child's own vars are consulted before them, so a child rebinding a
    /// name wins inside itself, which is what both of ninja's scopes do.
    ///
    /// DEFER(a package needs a value defined inside an `include`): the
    /// reverse direction is not implemented. Ninja's `include` shares the
    /// parent's scope outright, so a binding made in the included file is
    /// visible to the parent afterwards, while `subninja` gets a copy whose
    /// definitions do not leak back. Writing a child's bindings back needs
    /// them to outlive the child's buffer, which is upstream's own
    /// "keep the contents of all included files in memory" TODO; the
    /// forward direction needs no such storage. Nothing measured needs the
    /// reverse: the failing shape is a child reading the root's compiler.
    pub fn parse_with(
        &mut self,
        path: PathBuf,
        text: &str,
        inherited: &[&dyn eval::Env],
    ) -> anyhow::Result<()> {
        let filename = std::sync::Arc::new(path);

        let mut parser = parse::Parser::new(text);
        // The files of the last order-only list, for a step that repeats it.
        let mut order_only = Vec::new();

        loop {
            let stmt = match parser
                .read()
                .map_err(|err| anyhow!(parser.format_parse_error(&filename, err)))?
            {
                None => break,
                Some(s) => s,
            };
            match stmt {
                Statement::Include(id) => {
                    let envs = chain(&[&parser.vars], inherited);
                    trace::scope("include", || self.evaluate_and_read_file(id, &envs))?
                }
                Statement::Subninja(id) => {
                    let envs = chain(&[&parser.vars], inherited);
                    trace::scope("subninja", || self.evaluate_and_read_file(id, &envs))?
                }
                Statement::Default(defaults) => {
                    let evaluated =
                        self.evaluate_paths(defaults, &chain(&[&parser.vars], inherited));
                    self.default.extend(evaluated);
                }
                Statement::Rule(rule) => {
                    let mut vars: SmallMap<String, eval::EvalString<String>> = SmallMap::default();
                    for (name, val) in rule.vars.into_iter() {
                        // TODO: We should not need to call .into_owned() here
                        // if we keep the contents of all included files in
                        // memory.
                        vars.insert(name.to_owned(), val.into_owned());
                    }
                    self.rules.insert(rule.name.to_owned(), vars);
                }
                Statement::Build(build) => {
                    let envs = chain(&[&parser.vars], inherited);
                    self.add_build(filename.clone(), &envs, build, &mut order_only)?
                }
                Statement::Pool(pool) => {
                    self.pools.insert(pool.name.to_string(), pool.depth);
                }
            };
        }
        self.builddir = parser.vars.get("builddir").cloned();
        Ok(())
    }
}

/// State loaded by read().
pub struct State {
    pub graph: graph::Graph,
    pub db: db::Writer,
    pub hashes: graph::Hashes,
    pub default: Vec<FileId>,
    pub pools: SmallMap<String, usize>,
}

/// Load build.ninja/.n2_db and return the loaded build graph and state.
pub fn read(build_filename: &str) -> anyhow::Result<State> {
    let mut loader = Loader::new();
    trace::scope("loader.read_file", || {
        let id = loader
            .graph
            .files
            .id_from_canonical(to_owned_canon_path(build_filename));
        loader.read_file(id, &[])
    })?;
    let mut hashes = graph::Hashes::default();
    let db = trace::scope("db::open", || {
        let mut db_path = PathBuf::from(".n2_db");
        if let Some(builddir) = &loader.builddir {
            db_path = Path::new(&builddir).join(db_path);
            if let Some(parent) = db_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
        };
        db::open(&db_path, &mut loader.graph, &mut hashes)
    })
    .map_err(|err| anyhow!("load .n2_db: {}", err))?;
    Ok(State {
        graph: loader.graph,
        db,
        hashes,
        default: loader.default,
        pools: loader.pools,
    })
}

#[cfg(test)]
mod order_only_tests {
    use super::*;

    /// Each step's files, by kind, of a manifest whose lists may repeat.
    fn steps(text: &str) -> Vec<[Vec<String>; 4]> {
        let graph = parse("build.ninja", text.to_string()).unwrap();
        let of = |ids: &[FileId]| ids.iter().map(|id| graph.file(*id).name.clone()).collect();
        let step = |build: &graph::Build| {
            let ins = &build.ins;
            let (explicit, rest) = ins.ids.split_at(ins.explicit);
            let (implicit, rest) = rest.split_at(ins.implicit);
            let (order_only, validation) = rest.split_at(ins.order_only);
            [of(explicit), of(implicit), of(order_only), of(validation)]
        };
        graph
            .builds
            .all_ids()
            .map(|id| step(&graph.builds[id]))
            .collect()
    }

    /// A list that repeats the last one is not read again, and the step has
    /// what it would have had: here beside the same lists spelled apart, by a
    /// space more before the first path of every other one.
    #[test]
    fn a_repeated_order_only_list_is_the_list_it_repeats() {
        let lists = [
            "|| a b",
            "|| a b",
            "|| a b c",
            "|| a",
            "|| a |@ v",
            "|| a |@ v w",
            "|| a",
            "",
            "|@ v",
            "|| a",
            "| i || a",
            "| i j || a",
            "|| $x",
            "|| $x",
            "|| a",
            "|| ./a b/../c",
            "|| ./a b/../c",
        ];
        let text = |apart: bool| {
            let mut text = String::from("rule r\n  command = c\n");
            for (n, list) in lists.iter().enumerate() {
                let list = match apart && n % 2 == 1 {
                    true => list.replace("|| ", "||  "),
                    false => list.to_string(),
                };
                text += &format!("x = x{n}\nbuild o{n}: r s{n} {list}\n  k = v\n");
            }
            text
        };
        let (reused, read) = (steps(&text(false)), steps(&text(true)));
        assert_eq!(reused, read);
        assert_eq!(reused.len(), lists.len());
        assert_eq!(reused[1][2], ["a", "b"]);
        assert_eq!(reused[5][2..], [vec!["a"], vec!["v", "w"]]);
        assert_eq!(reused[13][2], ["x13"]);
        assert_eq!(reused[16][2], ["a", "c"]);
    }
}

/// Parse a single file's content.
#[cfg(test)]
mod shell_escape_tests {
    use super::shell_escape_into;

    fn esc(p: &str) -> String {
        let mut s = String::new();
        shell_escape_into(p, &mut s);
        s
    }

    /// Ninja's own cases: a safe path is bare, a space is quoted, an
    /// embedded quote is spelled `'\''`, and the safe set is exactly
    /// alphanumerics plus `_+-./`, so a non-ASCII name is quoted too.
    #[test]
    fn in_out_are_escaped_as_ninja_escapes_them() {
        assert_eq!(
            esc("test/khronos_typedefs.c.o"),
            "test/khronos_typedefs.c.o"
        );
        assert_eq!(esc("a+b-c.d/e_f"), "a+b-c.d/e_f");
        assert_eq!(
            esc("test/khronos typedefs.p/x.o"),
            "'test/khronos typedefs.p/x.o'"
        );
        assert_eq!(esc("it's.o"), "'it'\\''s.o'");
        assert_eq!(esc("a=b"), "'a=b'");
        assert_eq!(esc("reykjav\u{ed}k.md"), "'reykjav\u{ed}k.md'");
    }
}

#[cfg(test)]
pub fn parse(name: &str, mut content: String) -> anyhow::Result<graph::Graph> {
    content.push('\0');
    let mut loader = Loader::new();
    trace::scope("loader.read_file", || {
        loader.parse(PathBuf::from(name), &content)
    })?;
    Ok(loader.graph)
}
