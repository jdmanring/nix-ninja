use super::{closure_step, ClosureStep};

#[test]
fn a_fresh_directory_under_the_cap_is_scanned() {
    assert_eq!(closure_step(true, 3, 64), ClosureStep::Scan);
}

#[test]
fn over_the_cap_refuses_rather_than_truncating() {
    assert_eq!(closure_step(true, 65, 64), ClosureStep::Refuse);
}

/// The ordering that was wrong. A directory already walked is skipped
/// because it is a duplicate, and that answer must not depend on how
/// full the set is - a repeat arriving after the cap is still a repeat,
/// not a reason to fail the build.
#[test]
fn a_duplicate_is_seen_even_when_the_set_is_over_the_cap() {
    assert_eq!(closure_step(false, 9_000, 64), ClosureStep::Seen);
}

/// Paths computed from `__file__`, in the spellings qtwebengine 6.11.2's
/// Chromium scripts use (copied from their source).
#[test]
fn computed_paths_follow_names_from_the_file() {
    use std::path::{Path, PathBuf};
    let grd = Path::new(
        "../src/third_party/blink/renderer/build/scripts/generate_permission_element_grd.py",
    );
    let body = "import os\n_SRC_PATH = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..', '..', '..', '..'))\nsys.path.append(os.path.join(_SRC_PATH, 'tools', 'grit'))\n";
    assert_eq!(
        super::py_computed_paths(grd, body).1,
        vec![PathBuf::from("../src/tools/grit")]
    );

    let probes =
        Path::new("s/third_party/blink/renderer/build/scripts/make_instrumenting_probes.py");
    let body = "_MODULE_PATH = os.path.dirname(os.path.realpath(__file__))\n_THIRD_PARTY_DIR = os.path.normpath(os.path.join(_MODULE_PATH, os.pardir, os.pardir, os.pardir, os.pardir))\nsys.path.insert(1, _THIRD_PARTY_DIR)\n";
    assert_eq!(
        super::py_computed_paths(probes, body).1,
        vec![PathBuf::from("s/third_party")]
    );

    // mesa 26.3.2's src/amd/common/gfx10_format_table.py, verbatim.
    let gfx = Path::new("../src/amd/common/gfx10_format_table.py");
    let body = "AMD_REGISTERS = os.path.abspath(os.path.join(os.path.dirname(sys.argv[0]), \"../registers\"))\nUTIL_FORMAT = os.path.abspath(os.path.join(os.path.dirname(sys.argv[0]), \"../../util/format\"))\nsys.path.extend([AMD_REGISTERS, UTIL_FORMAT])\n";
    assert_eq!(
        super::py_computed_paths(gfx, body).1,
        vec![
            PathBuf::from("../src/amd/registers"),
            PathBuf::from("../src/util/format")
        ]
    );

    let tp = Path::new("s/third_party/perfetto/tools/gen_tp_table_headers.py");
    let body = "ROOT_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))\nsys.path.append(os.path.join(ROOT_DIR))\n";
    assert_eq!(
        super::py_computed_paths(tp, body).1,
        vec![PathBuf::from("s/third_party/perfetto")]
    );

    let ts = Path::new("d/src/scripts/build/typescript/ts_library.py");
    let body = "from os import path\n_CURRENT_DIR = path.join(path.dirname(__file__))\nROOT_DIRECTORY_OF_REPOSITORY = path.join(_CURRENT_DIR, '..', '..', '..')\nNODE_MODULES_DIRECTORY = path.join(ROOT_DIRECTORY_OF_REPOSITORY,\n                                  'node_modules')\nTSC_LOCATION = path.join(NODE_MODULES_DIRECTORY, 'typescript', 'bin', 'tsc')\nRESOURCES_INSPECTOR_PATH = path.join(os.getcwd(), 'resources', 'inspector')\ndef f():\n    X = path.join(_CURRENT_DIR, 'local')\nY = path.join(X, 'under')\n";
    let (values, sys, _) = &*super::py_computed_paths(ts, body);
    assert!(sys.is_empty());
    assert!(
        values.contains(&PathBuf::from("d/src/node_modules/typescript/bin/tsc")),
        "{values:?}"
    );
    assert!(
        !values.iter().any(|v| v.ends_with("resources/inspector")),
        "getcwd is no answer"
    );
    assert!(
        !values.iter().any(|v| v.ends_with("under")),
        "a block-local name is not module level"
    );
}

/// bind_gen's package_initializer.py join, copied from source.
#[test]
fn a_join_onto_the_source_root_is_read() {
    use std::path::PathBuf;
    let d = super::Scratch::new(format!("nn-rootsrc-{}", std::process::id()));
    let py = d.join("package_initializer.py");
    std::fs::write(&py, "        union_name_config = os.path.abspath(\n            os.path.join(self._root_src_dir, \"third_party\", \"blink\",\n                         \"renderer\", \"bindings\", \"union_name_map.conf\"))\n").unwrap();
    assert_eq!(
        super::root_src_dir_joins(&py),
        vec![PathBuf::from(
            "third_party/blink/renderer/bindings/union_name_map.conf"
        )]
    );
    assert_eq!(
        super::root_src_dir_arg("python3 x.py --root_src_dir ../../src --root_gen_dir gen")
            .as_deref(),
        Some("../../src")
    );
    assert_eq!(
        super::root_src_dir_arg("python3 x.py --root_src_dir=../../src").as_deref(),
        Some("../../src")
    );
}

/// The `-p` values gen_ssl_error_assistant_proto.py takes, as the
/// round's edge spells them (a trailing `/` on the second), in every
/// spelling optparse accepts.
#[test]
fn binary_proto_paths_read_every_spelling() {
    let dir = std::env::temp_dir().join(format!("nn-binary-proto-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("b")).unwrap();
    std::fs::create_dir_all(dir.join("s")).unwrap();
    let import = "from binary_proto_generator import BinaryProtoGenerator\n";
    std::fs::write(dir.join("s/gen_ssl_error_assistant_proto.py"), import).unwrap();
    std::fs::write(dir.join("b/g.py"), import).unwrap();
    std::fs::write(dir.join("b/other.py"), "import sys\n").unwrap();
    let read = |c: &str| super::binary_proto_paths(c, &dir.join("b"));
    assert_eq!(
        read(
            "python3 ../s/gen_ssl_error_assistant_proto.py -w -i x.asciipb -d gen/c \
                 -o x.pb -p pyproto -p pyproto/components/security_interstitials/content/"
        ),
        vec![
            "pyproto",
            "pyproto/components/security_interstitials/content"
        ]
    );
    assert_eq!(
        read("python3 g.py --path a/b --path=c -p -w"),
        vec!["a/b", "c"]
    );
    assert!(read("python3 g.py -o x").is_empty());
    // Another tool's `-p` names nothing here, nor does one with no script.
    assert!(read("python3 other.py -p a/b").is_empty());
    assert!(read("mkdir -p a/b").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rollup bin the failing task carried alone gives its scoped
/// package; an unscoped bin its package; a file outside any `bin/`, a
/// package dir itself, and a path with no node_modules give None.
#[test]
fn a_node_modules_bin_names_its_package() {
    let nm = "../s/devtools-frontend/src/node_modules";
    assert_eq!(
        super::node_bin_package(std::path::Path::new(&format!(
            "{nm}/@rollup/wasm-node/dist/bin/rollup"
        ))),
        Some(std::path::PathBuf::from(format!("{nm}/@rollup/wasm-node")))
    );
    assert_eq!(
        super::node_bin_package(std::path::Path::new(&format!("{nm}/typescript/bin/tsc"))),
        Some(std::path::PathBuf::from(format!("{nm}/typescript")))
    );
    for p in [
        format!("{nm}/typescript/lib/lib.d.ts"),
        format!("{nm}/@rollup/wasm-node"),
        format!("{nm}/bin"),
        "scripts/bin/tool".to_string(),
    ] {
        assert_eq!(
            super::node_bin_package(std::path::Path::new(&p)),
            None,
            "{p}"
        );
    }
}

/// The resource_ids spec's own spellings (SRCDIR, a commented key, a
/// generated key) and the command GN writes for it.
#[test]
fn a_resource_ids_spec_names_its_source_manifests() {
    let d = super::Scratch::new(format!("nn-rids-{}", std::process::id()));
    let spec = d.join("tools/gritsettings/resource_ids.spec");
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(
            &spec,
            "{\n  # \"SRCDIR\" is special: \"x.grd\"\n  \"SRCDIR\": \"../..\",\n  \"chrome/app/chromium_strings.grd\": {\n    \"messages\": [800],\n  },\n  \"<(SHARED_INTERMEDIATE_DIR)/a/resources.grd\": {\n    \"includes\": [900],\n  },\n}\n",
        )
        .unwrap();
    assert_eq!(
        super::resource_ids_spec_grds(&spec),
        vec![d.join("chrome/app/chromium_strings.grd")]
    );
    assert_eq!(
            super::grit_resource_ids_spec("python3 ../s/tools/grit/grit.py update_resource_ids -o gen/x --add-header --input ../s/tools/gritsettings/resource_ids.spec").as_deref(),
            Some("../s/tools/gritsettings/resource_ids.spec")
        );
    assert_eq!(
        super::grit_resource_ids_spec("python3 grit.py build --input x.spec"),
        None
    );
}

/// gen_ssl_error_assistant_proto.py's splatted join, copied from source.
#[test]
fn a_splatted_pardir_list_is_followed() {
    use std::path::{Path, PathBuf};
    let ssl =
        Path::new("s/chrome/browser/ssl/ssl_error_assistant/gen_ssl_error_assistant_proto.py");
    let body = "proto_generator_path = os.path.normpath(os.path.join(os.path.abspath(__file__),\n    *[os.path.pardir] * 5 + ['components/resources/protobufs']))\nsys.path.insert(0, proto_generator_path)\n";
    assert_eq!(
        super::py_computed_paths(ssl, body).1,
        vec![PathBuf::from("s/components/resources/protobufs")]
    );
}

/// make_instrumenting_probes.py's own spellings, copied from its source:
/// the split tuple and the jinja template root inside a function.
#[test]
fn a_split_tuple_and_a_jinja_loader_root_are_followed() {
    use std::path::{Path, PathBuf};
    let f = Path::new("s/third_party/blink/renderer/build/scripts/make_instrumenting_probes.py");
    let body = "_MODULE_PATH, _ = os.path.split(os.path.realpath(__file__))\n_THIRD_PARTY_DIR = os.path.normpath(\n    os.path.join(_MODULE_PATH, os.pardir, os.pardir, os.pardir, os.pardir))\nsys.path.insert(1, _THIRD_PARTY_DIR)\ndef initialize_jinja_env(config, cache_dir):\n    jinja_env = jinja2.Environment(\n        loader=jinja2.FileSystemLoader(\n            os.path.join(_MODULE_PATH, \"templates\")),\n        keep_trailing_newline=True)\n";
    let (_, sys, dirs) = &*super::py_computed_paths(f, body);
    assert_eq!(*sys, vec![PathBuf::from("s/third_party")]);
    assert_eq!(
        *dirs,
        vec![PathBuf::from(
            "s/third_party/blink/renderer/build/scripts/templates"
        )]
    );
}

/// A node script's bare require resolves to the nearest node_modules
/// package walking up, its package.json dependencies follow, relative
/// requires are files, builtins are nothing (devtools-frontend layout).
#[test]
fn a_node_script_carries_the_packages_it_requires() {
    use std::path::{Path, PathBuf};
    let d = super::Scratch::new(format!("nn-node-req-{}", std::process::id()));
    let bd = d.join("out");
    let src = d.join("src");
    for p in [
        "scripts/build",
        "node_modules/uuid",
        "node_modules/dep",
        "node_modules/@s/p",
        "third_party/node",
    ] {
        std::fs::create_dir_all(src.join(p)).unwrap();
    }
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::write(src.join("scripts/build/gen.js"), "const {v4} = require('uuid');\nconst fs = require('fs');\nconst h = require('./helper.js');\nimport x from '@s/p/sub';\n").unwrap();
    std::fs::write(
        src.join("scripts/build/helper.js"),
        "require('node:path');\n",
    )
    .unwrap();
    std::fs::write(
        src.join("node_modules/uuid/package.json"),
        r#"{"dependencies":{"dep":"1"}}"#,
    )
    .unwrap();
    std::fs::write(src.join("node_modules/dep/package.json"), "{}").unwrap();
    std::fs::write(src.join("node_modules/@s/p/package.json"), "{}").unwrap();
    let args: Vec<String> = [
        "python3",
        "../src/third_party/node/node.py",
        "../src/scripts/build/gen.js",
        "gen/out.json",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (files, pkgs) = super::node_script_requires(&bd, Path::new(""), &args);
    assert_eq!(files, vec!["../src/scripts/build/helper.js".to_string()]);
    let mut pkgs = pkgs;
    pkgs.sort();
    assert_eq!(
        pkgs,
        vec![
            PathBuf::from("../src/node_modules/@s/p"),
            PathBuf::from("../src/node_modules/dep"),
            PathBuf::from("../src/node_modules/uuid")
        ]
    );
    // rollup's shape: an extensionless bin inside a scoped package.
    std::fs::create_dir_all(src.join("node_modules/@rollup/wasm-node/dist/bin")).unwrap();
    std::fs::write(
        src.join("node_modules/@rollup/wasm-node/dist/bin/rollup"),
        "require('../shared/rollup.js');\n",
    )
    .unwrap();
    std::fs::write(
        src.join("node_modules/@rollup/wasm-node/package.json"),
        "{}",
    )
    .unwrap();
    let bin: Vec<String> = [
        "python3",
        "../src/third_party/node/node.py",
        "../src/node_modules/@rollup/wasm-node/dist/bin/rollup",
        "--silent",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        super::node_script_requires(&bd, Path::new(""), &bin).1,
        vec![PathBuf::from("../src/node_modules/@rollup/wasm-node")]
    );
    let other: Vec<String> = ["node", "../src/scripts/build/gen.js"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        super::node_script_requires(&bd, Path::new(""), &other),
        (Vec::new(), Vec::new())
    );
}

/// devtools' shape: a source imports a sibling module through `.js`, whose
/// declaration sits beside it as `.d.ts`; what that file imports follows.
#[test]
fn a_ts_library_source_carries_its_relative_imports() {
    use std::path::Path;
    let d = super::Scratch::new(format!("nn-ts-imp-{}", std::process::id()));
    let bd = d.join("out");
    std::fs::create_dir_all(d.join("fe/ui/ch")).unwrap();
    std::fs::create_dir_all(d.join("fe/third_party/cm/chunk")).unwrap();
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::write(
        d.join("fe/ui/ch/CodeHighlighter.ts"),
        "import * as CM from '../../third_party/cm/cm.js';\nimport 'lit';\n",
    )
    .unwrap();
    std::fs::write(
        d.join("fe/third_party/cm/cm.d.ts"),
        "export * from './chunk/a.js';\n",
    )
    .unwrap();
    std::fs::write(d.join("fe/third_party/cm/chunk/a.d.ts"), "").unwrap();
    let args: Vec<String> = [
        "python3",
        "../scripts/ts_library.py",
        "--sources",
        "../fe/ui/ch/CodeHighlighter.ts",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut got = super::ts_library_imports(&bd, Path::new(""), &args);
    got.sort();
    assert_eq!(
        got,
        vec![
            "../fe/third_party/cm/chunk/a.d.ts".to_string(),
            "../fe/third_party/cm/cm.d.ts".to_string()
        ]
    );
    let not: Vec<String> = ["tsc", "../fe/ui/ch/CodeHighlighter.ts"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(super::ts_library_imports(&bd, Path::new(""), &not).is_empty());
}

/// devtools' acorn: `acorn.ts` imports `./package/dist/acorn.mjs`, beside
/// which sit `acorn.d.mts` (what tsc resolves) and the UMD `acorn.d.ts`
/// (reached only through `acorn.d.mts`). The `.d.mts` is carried and its
/// own import follows to the `.d.ts`.
#[test]
fn an_mjs_import_resolves_to_its_d_mts() {
    use std::path::Path;
    let d = super::Scratch::new(format!("nn-ts-mjs-{}", std::process::id()));
    let bd = d.join("out");
    std::fs::create_dir_all(d.join("fe/acorn/package/dist")).unwrap();
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::write(
        d.join("fe/acorn/acorn.ts"),
        "export * from './package/dist/acorn.mjs';\n",
    )
    .unwrap();
    std::fs::write(
        d.join("fe/acorn/package/dist/acorn.d.mts"),
        "export * from './acorn.js';\n",
    )
    .unwrap();
    std::fs::write(d.join("fe/acorn/package/dist/acorn.d.ts"), "").unwrap();
    std::fs::write(d.join("fe/acorn/package/dist/acorn.mjs"), "").unwrap();
    let args: Vec<String> = [
        "python3",
        "../s/ts_library.py",
        "--sources",
        "../fe/acorn/acorn.ts",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut got = super::ts_library_imports(&bd, Path::new(""), &args);
    got.sort();
    assert_eq!(
        got,
        vec![
            "../fe/acorn/package/dist/acorn.d.mts".to_string(),
            "../fe/acorn/package/dist/acorn.d.ts".to_string()
        ]
    );
}

/// devtools_paths.py's own line: a name spliced onto sys.path through a
/// runtime call is the script's to resolve; an evaluable splice and a
/// name nobody splices are not reported.
#[test]
fn a_name_the_script_splices_itself_is_not_guessed() {
    let d = super::Scratch::new(format!("nn-self-splice-{}", std::process::id()));
    std::fs::write(d.join("devtools_paths.py"), "def node_path():\n    try:\n        old_sys_path = sys.path[:]\n        sys.path.append(path.join(third_party_path(), 'node'))\n        import node\n    finally:\n        sys.path = old_sys_path\n").unwrap();
    std::fs::write(d.join("other.py"), "sys.path.append(os.path.join(os.path.dirname(__file__), 'grit'))\nimport grit\nimport json5\n").unwrap();
    std::fs::create_dir_all(d.join("grit")).unwrap();
    let wanted = ["node".to_string(), "grit".to_string(), "json5".to_string()];
    assert_eq!(
        super::python_self_spliced_names(&d, &wanted),
        vec!["node".to_string()]
    );
}

/// devtools' argv: `--deps` values are relative to the output tsconfig's
/// directory, several may follow one flag, and a `--` flag ends them.
#[test]
fn ts_library_deps_resolve_from_the_output_tsconfig_dir() {
    let args: Vec<String> = [
        "python3",
        "../s/ts_library.py",
        "--tsconfig_output_location",
        "gen/fe/ui/input/b-tsconfig.json",
        "--deps",
        "./css_files-tsconfig.json",
        "../../core/x-tsconfig.json",
        "--front_end_directory",
        "../fe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        super::ts_library_dep_tsconfigs(&args),
        vec![
            "gen/fe/ui/input/css_files-tsconfig.json".to_string(),
            "gen/fe/core/x-tsconfig.json".to_string()
        ]
    );
    assert!(super::ts_library_dep_tsconfigs(&args[2..]).is_empty());
}

/// grit's Windows separators, and what a flattened page inlines.
#[test]
fn a_grd_backslash_path_and_its_inlined_files_are_carried() {
    let d = super::Scratch::new(format!("nn-grd-flat-{}", std::process::id()));
    std::fs::create_dir_all(d.join("resources/ntp")).unwrap();
    std::fs::write(d.join("b.grd"), "<structure name=\"X\" file=\"resources\\ntp\\tab.html\" flattenhtml=\"true\" type=\"chrome_html\" />").unwrap();
    std::fs::write(d.join("resources/ntp/tab.html"), "<link rel=\"stylesheet\" href=\"tab.css\"><script src=\"tab.js\"></script><img src=\"chrome://theme/x\"><a href=\"#top\">").unwrap();
    std::fs::write(
        d.join("resources/ntp/tab.css"),
        "body{background:url(bg.png)}",
    )
    .unwrap();
    std::fs::write(d.join("resources/ntp/tab.js"), "").unwrap();
    std::fs::write(d.join("resources/ntp/bg.png"), "").unwrap();
    let refs = super::grd_references(&d.join("b.grd")).unwrap();
    assert_eq!(refs, vec![d.join("resources/ntp/tab.html")]);
    let mut got = super::html_inline_closure(&refs);
    got.sort();
    assert_eq!(
        got,
        vec![
            d.join("resources/ntp/bg.png"),
            d.join("resources/ntp/tab.css"),
            d.join("resources/ntp/tab.js")
        ]
    );
}

/// i18n's locales_js shape: a copied tsconfig names a generated file.
#[test]
fn a_copied_tsconfig_lists_its_files_in_the_gen_dir() {
    let d = super::Scratch::new(format!("nn-copied-ts-{}", std::process::id()));
    let bd = d.join("out");
    std::fs::create_dir_all(d.join("fe/i18n")).unwrap();
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::write(
        d.join("fe/i18n/locales_js-tsconfig.json"),
        r#"{"compilerOptions":{"composite":true},"files":["locales.js"]}"#,
    )
    .unwrap();
    let args: Vec<String> = [
        "python3",
        "node.py",
        "../s/copy-files.js",
        "../fe/i18n",
        "gen/fe/i18n",
        "locales.d.ts,locales_js-tsconfig.json",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        super::copied_tsconfig_files(&args, &bd),
        vec![(
            "gen/fe/i18n/locales_js-tsconfig.json".to_string(),
            "gen/fe/i18n/locales.js".to_string()
        )]
    );
}

/// blink's gperf edge shape: `--gperf gperf`, and the `=` spelling.
#[test]
fn a_tool_flag_names_a_bare_program() {
    let c = "python3 ../build/run_with_pythonpath.py -I ../x ../blink/scripts/gperf.py --gperf gperf --output_dir gen/x";
    assert_eq!(super::tool_flag_bare_programs(c), vec!["gperf".to_string()]);
    assert_eq!(
        super::tool_flag_bare_programs("x --gperf=/nix/store/a-gperf/bin/gperf"),
        Vec::<String>::new()
    );
    assert_eq!(
        super::tool_flag_bare_programs("x --bison=bison"),
        vec!["bison".to_string()]
    );
    // The color_data.cc edge's operand spelling, and its negative: the
    // same token after another script names nothing.
    let positional = "python3 ../s/run_with_pythonpath.py -I ../s ../s/gperf.py gperf \
                          --key-positions=\\* -D -s 2 ../c/color_data.gperf --output-file=gen/c.cc";
    assert_eq!(
        super::tool_flag_bare_programs(positional),
        vec!["gperf".to_string()]
    );
    assert_eq!(
        super::tool_flag_bare_programs("python3 ../s/make.py gperf -o x"),
        Vec::<String>::new()
    );
    // A quoted script is named as the shell would run it: the operand
    // spelling, where the script's name alone decides.
    for q in ["\"../s/gperf.py\"", "'../s/gperf.py'"] {
        assert_eq!(
            super::tool_flag_bare_programs(&format!("python3 {q} gperf -o gen/c.cc")),
            vec!["gperf".to_string()],
            "{q}"
        );
    }
}

/// The event_handler_names.h edge's roots, and nothing for a command
/// that is not run_with_pythonpath.py even when it passes `-I`.
#[test]
fn run_with_pythonpath_roots_are_its_dash_i_values() {
    assert_eq!(
        super::run_with_pythonpath_roots(
            "python3 ../c/blink/renderer/build/scripts/run_with_pythonpath.py \
                 -I ../c/blink/renderer/bindings/scripts ../c/gen_names.py --webidl x -I y"
        ),
        vec!["../c/blink/renderer/bindings/scripts", "y"]
    );
    assert!(super::run_with_pythonpath_roots("cc -I ../inc -c a.c").is_empty());
}

/// generate-tsconfig.js's three dep spellings, from the script's rule.
#[test]
fn generated_tsconfig_references_follow_the_script_rule() {
    let args: Vec<String> = [
        "python3",
        "node.py",
        "../s/generate-tsconfig.js",
        "gen/fe/core/platform/bundle-tsconfig.json",
        "../fe/core/platform/platform.ts",
        ":platform",
        "../../core/i18n:bundle",
        "../../panels/mobile_throttling",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        super::generate_tsconfig_file(&args).as_deref(),
        Some("../fe/core/platform/platform.ts")
    );
    assert_eq!(
        super::generate_tsconfig_declaration(&args),
        vec!["gen/fe/core/platform/platform.d.ts".to_string()]
    );
    assert_eq!(
        super::generate_tsconfig_bundle(&args),
        vec!["gen/fe/core/platform/platform.js".to_string()]
    );
    assert_eq!(
        super::generate_tsconfig_references(&args),
        vec![
            "gen/fe/core/platform/platform-tsconfig.json".to_string(),
            "gen/fe/core/i18n/bundle-tsconfig.json".to_string(),
            "gen/fe/panels/mobile_throttling/mobile_throttling-tsconfig.json".to_string(),
        ]
    );
}

/// generate_css_js_files.js's argv as qtwebengine 6.11.2 passes it.
#[test]
fn css_js_generation_declares_the_tsconfig_it_writes() {
    use std::path::{Path, PathBuf};
    let b = Path::new("/build/q/build");
    let c = "/nix/store/x-python3/bin/python3.14 ../src/third_party/node/node.py ../src/devtools/scripts/build/generate_css_js_files.js 1757221200 false css_files ../src/devtools/front_end/ui/input gen/fe/ui/input checkbox.css,textInput.css";
    assert_eq!(
        super::css_js_tsconfig_writes(c, b),
        vec![PathBuf::from("gen/fe/ui/input/css_files-tsconfig.json")]
    );
    assert!(super::css_js_tsconfig_writes("python3 node.py other.js a b c d e", b).is_empty());
}

/// qtwebengine 6.11.2's own command lines (ninja's `$:` unescaped, as n2
/// hands them over): the bundle references `:css_files` and
/// `../:css_files`, a ts_library names `./css_files-tsconfig.json`, and
/// each spelling finds the css edge that writes the tsconfig.
#[test]
fn every_css_tsconfig_spelling_finds_its_writer() {
    use n2::graph::FileId;
    use std::path::Path;
    let b = Path::new("/build/qtwebengine-everywhere-src-6.11.2/build/src/core/Release/x86_64");
    let node = "/nix/store/x-python3/bin/python3.14 ../../../../../src/3rdparty/chromium/third_party/node/node.py";
    let fe = "../../../../../src/3rdparty/chromium/third_party/devtools-frontend/src";
    let g = "gen/third_party/devtools-frontend/src/front_end";
    let css = |dir: &str, files: &str| {
        format!("{node} {fe}/scripts/build/generate_css_js_files.js 1757221200 false css_files {fe}/front_end/{dir} {g}/{dir} {files}")
    };
    let (ch_css, legacy_css) = (
        css("ui/components/code_highlighter", "codeHighlighter.css"),
        css("ui/legacy", "dialog.css,popover.css"),
    );
    let (ch, legacy) = ([FileId::from(1)], [FileId::from(2), FileId::from(3)]);
    let writers = super::undeclared_tsconfig_writers(
        [
            (ch_css.as_str(), &ch[..]),
            (legacy_css.as_str(), &legacy[..]),
            ("python3 node.py other.js a b c d e", &[FileId::from(9)][..]),
        ]
        .into_iter(),
        b,
    );
    assert_eq!(writers.len(), 2);
    let words = |c: String| shell_words::split(&c).unwrap();
    let refs = |args: Vec<String>| {
        super::generate_tsconfig_references(&args)
            .into_iter()
            .chain(super::ts_library_dep_tsconfigs(&args))
            .flat_map(|d| super::tsconfig_reference_nodes(&d, |_| None, &writers))
            .collect::<Vec<_>>()
    };
    assert_eq!(
            refs(words(format!("{node} {fe}/scripts/build/ninja/generate-tsconfig.js {g}/ui/components/code_highlighter/bundle-tsconfig.json {fe}/front_end/ui/components/code_highlighter/code_highlighter.ts :code_highlighter :css_files"))),
            ch.to_vec()
        );
    assert_eq!(
            refs(words(format!("{node} {fe}/scripts/build/ninja/generate-tsconfig.js {g}/ui/legacy/theme_support/bundle-tsconfig.json {fe}/front_end/ui/legacy/theme_support/theme_support.ts :theme_support ../:css_files"))),
            legacy.to_vec()
        );
    assert_eq!(
            refs(words(format!("/nix/store/x-python3/bin/python3.14 {fe}/scripts/build/typescript/ts_library.py --tsconfig_output_location {g}/ui/legacy/legacy-tsconfig.json --deps ./css_files-tsconfig.json ./legacy-tsconfig.json --front_end_directory {g}/ui/legacy"))),
            legacy.to_vec()
        );
}

/// qtwebengine 6.11.2's entrypoint projects as n2 hands them over: each
/// carries its bundle, which a rollup importer reads (tasks mhbrw58i,
/// gwcqxq6c), beside its declaration and references.
#[test]
fn an_entrypoint_project_carries_its_bundle() {
    use std::path::Path;
    let b = Path::new("/build/qtwebengine-everywhere-src-6.11.2/build/src/core/Release/x86_64");
    let node = "/nix/store/x-python3/bin/python3.14 ../../../../../src/3rdparty/chromium/third_party/node/node.py";
    let fe = "../../../../../src/3rdparty/chromium/third_party/devtools-frontend/src";
    let g = "gen/third_party/devtools-frontend/src/front_end";
    let carries =
        |c: String| super::tsconfig_project_carries(&shell_words::split(&c).unwrap(), b, |_| false);
    assert_eq!(
            carries(format!("{node} {fe}/scripts/build/ninja/generate-tsconfig.js {g}/third_party/web-vitals/bundle-tsconfig.json {fe}/front_end/third_party/web-vitals/web-vitals.ts :web-vitals")),
            vec![
                format!("{g}/third_party/web-vitals/web-vitals-tsconfig.json"),
                format!("{g}/third_party/web-vitals/web-vitals.d.ts"),
                format!("{g}/third_party/web-vitals/web-vitals.js"),
            ]
        );
    assert_eq!(
            carries(format!("{node} {fe}/scripts/build/ninja/generate-tsconfig.js {g}/entrypoints/formatter_worker/formatter_actions-tsconfig.json {fe}/front_end/entrypoints/formatter_worker/FormatterActions.ts")),
            vec![
                format!("{g}/entrypoints/formatter_worker/FormatterActions.d.ts"),
                format!("{g}/entrypoints/formatter_worker/FormatterActions.js"),
            ]
        );
    // A ts_library project carries its references and no bundle.
    assert_eq!(
            carries(format!("/nix/store/x-python3/bin/python3.14 {fe}/scripts/build/typescript/ts_library.py --tsconfig_output_location {g}/models/live-metrics/web-vitals-injected/web-vitals-injected-tsconfig.json --deps ../../../third_party/web-vitals/bundle-tsconfig.json --front_end_directory {g}/models/live-metrics/web-vitals-injected")),
            vec![format!("{g}/third_party/web-vitals/bundle-tsconfig.json")]
        );
}

/// A referenced tsconfig with a node is that node; one only a css edge
/// writes is that edge's declared outputs; an unknown one is nothing.
#[test]
fn an_undeclared_referenced_tsconfig_rides_its_writer() {
    use n2::graph::FileId;
    use rustc_hash::FxHashMap as HashMap;
    use std::path::PathBuf;
    let (declared, css_a, css_b) = (FileId::from(7), FileId::from(11), FileId::from(12));
    let writers: HashMap<PathBuf, Vec<FileId>> = [(
        PathBuf::from("gen/fe/ch/css_files-tsconfig.json"),
        vec![css_a, css_b],
    )]
    .into_iter()
    .collect();
    let lookup = |p: &str| (p == "gen/fe/ch/code_highlighter-tsconfig.json").then_some(declared);
    assert_eq!(
        super::tsconfig_reference_nodes(
            "gen/fe/ch/code_highlighter-tsconfig.json",
            lookup,
            &writers
        ),
        vec![declared]
    );
    assert_eq!(
        super::tsconfig_reference_nodes("gen/fe/ch/css_files-tsconfig.json", lookup, &writers),
        vec![css_a, css_b]
    );
    assert!(
        super::tsconfig_reference_nodes("gen/fe/ch/other-tsconfig.json", lookup, &writers)
            .is_empty()
    );
}

/// A file in node_modules carries its package, a scope dir is carried, a
/// plain directory is not.
#[test]
fn a_computed_node_module_path_carries_its_package() {
    let d = super::Scratch::new(format!("nn-carry-{}", std::process::id()));
    std::fs::create_dir_all(d.join("node_modules/typescript/bin")).unwrap();
    std::fs::create_dir_all(d.join("node_modules/@types/node")).unwrap();
    std::fs::create_dir_all(d.join("config")).unwrap();
    std::fs::write(d.join("node_modules/typescript/bin/tsc"), b"").unwrap();
    std::fs::write(d.join("config/base.json"), b"").unwrap();
    assert_eq!(
        super::computed_path_carry(&d.join("node_modules/typescript/bin/tsc")),
        Some(d.join("node_modules/typescript"))
    );
    assert_eq!(
        super::computed_path_carry(&d.join("node_modules/@types")),
        Some(d.join("node_modules/@types"))
    );
    assert_eq!(
        super::computed_path_carry(&d.join("config/base.json")),
        Some(d.join("config/base.json"))
    );
    assert_eq!(super::computed_path_carry(&d.join("config")), None);
    assert_eq!(super::computed_path_carry(&d.join("node_modules")), None);
}

/// The pass-over predicate counts FILES at every depth, and a directory
/// exactly at the cap is carried, not passed over.
#[test]
fn dir_exceeds_files_counts_nested_files_against_the_cap() {
    let d = super::Scratch::new(format!("nn-dir-exceeds-{}", std::process::id()));
    std::fs::create_dir_all(d.join("a/b")).unwrap();
    for f in ["x", "a/y", "a/b/z"] {
        std::fs::write(d.join(f), b"").unwrap();
    }
    assert!(super::dir_exceeds_files(&d, 2));
    assert!(!super::dir_exceeds_files(&d, 3));
    // syncqt: only an OUTPUT dir, and only over the cap.
    assert!(super::syncqt_passes_over("-binaryDir", &d, 2));
    assert!(!super::syncqt_passes_over("-binaryDir", &d, 3));
    assert!(!super::syncqt_passes_over("-sourceDir", &d, 2));
}

/// What an edge declares does not count against the cap, however it is
/// spelled; what it leaves out is returned to be carried, and a link to a
/// directory beside it as a link. One that leads elsewhere is walked.
#[test]
fn a_declared_file_does_not_count_against_the_directory_cap() {
    use std::os::unix::fs::symlink;
    let d = super::Scratch::new(format!("nn-undeclared-{}", std::process::id()));
    let build = d.join("build");
    for dir in ["build", "icons/16", "icons/a", "other"] {
        std::fs::create_dir_all(d.join(dir)).unwrap();
    }
    for f in ["icons/16/x.svg", "icons/index.theme", "other/z.svg"] {
        std::fs::write(d.join(f), b"").unwrap();
    }
    symlink("16", d.join("icons/16@2x")).unwrap();
    let dir = build.join("../icons");
    let below = |names: &[&str], cap| {
        super::undeclared_below(&build, &dir, names.iter().copied(), cap).unwrap()
    };
    let link = || vec![("../icons/16@2x".to_owned(), "16".to_owned())];
    let theme = d.join("icons/index.theme");
    let whole = d.join("icons/16/x.svg");
    for spelled in ["../icons/16/x.svg", whole.to_str().unwrap()] {
        assert_eq!(below(&[spelled], 1), Some((vec![theme.clone()], link())));
        assert_eq!(below(&[spelled], 0), None);
    }
    assert_eq!(below(&["../other/x.svg"], 1), None);

    symlink("../../other", d.join("icons/a/out")).unwrap();
    let (mut files, links) = below(&["../icons/16/x.svg"], 2).unwrap();
    files.sort();
    assert_eq!(files, [d.join("icons/a/out/z.svg"), theme]);
    assert_eq!(links, link());
}

/// A walk-found file renamed away before its upload (binutils `ar`'s
/// temp file under a parallel make). The upload fails the way the NAR
/// encoder fails on a file gone after canonicalize: `io::Error::other`,
/// kind Other, the `NotFound` already erased by nix-nar.
#[test]
fn a_file_gone_before_its_upload_is_dropped_and_nothing_else_is() {
    use std::cell::RefCell;
    use std::path::PathBuf;
    let d = super::Scratch::new(format!("nn-vanish-{}", std::process::id()));
    std::fs::create_dir_all(d.join("sub")).unwrap();
    for f in ["a", "b", "stf6eVPQ"] {
        std::fs::write(d.join(f), b"x").unwrap();
    }
    let nar_error = |p: &std::path::Path| {
        anyhow::Error::from(std::io::Error::other(format!(
            "IO error on {}: No such file or directory (os error 2)",
            p.display()
        )))
    };
    // Fails while any path it is handed is missing, as the encoder does.
    let calls = RefCell::new(Vec::<Vec<PathBuf>>::new());
    let upload = |ps: Vec<PathBuf>| -> anyhow::Result<usize> {
        calls.borrow_mut().push(ps.clone());
        match ps.iter().find(|p| !p.exists()) {
            Some(p) => Err(nar_error(p)),
            None => Ok(ps.len()),
        }
    };
    let listed = vec![d.join("a"), d.join("stf6eVPQ"), d.join("b")];
    std::fs::rename(d.join("stf6eVPQ"), d.join("lib.a")).unwrap();
    assert_eq!(
        super::upload_dropping_vanished("the walk", listed.clone(), upload).unwrap(),
        2
    );
    assert_eq!(
        *calls.borrow(),
        vec![listed.clone(), vec![d.join("a"), d.join("b")]],
        "one retry, with the vanished file dropped and the rest in walk order"
    );
    assert_eq!(
        super::still_present(vec![d.join("a"), d.join("sub")]),
        vec![d.join("a")],
        "a directory is not an upload"
    );

    // Every file present: the failure is not a vanish, and stands.
    calls.borrow_mut().clear();
    let denied = |ps: Vec<PathBuf>| -> anyhow::Result<usize> {
        calls.borrow_mut().push(ps);
        Err(anyhow::anyhow!("permission denied"))
    };
    let present = vec![d.join("a"), d.join("b")];
    let e = super::upload_dropping_vanished("the walk", present, denied).unwrap_err();
    assert!(format!("{e:#}").contains("permission denied"), "{e:#}");
    assert!(format!("{e:#}").contains("found by the walk"), "{e:#}");
    assert_eq!(calls.borrow().len(), 1, "no retry when nothing vanished");

    // A vanish and then a real failure: one retry, then the failure.
    calls.borrow_mut().clear();
    let gone = vec![d.join("a"), d.join("stf6eVPQ")];
    assert!(super::upload_dropping_vanished("the walk", gone, denied).is_err());
    assert_eq!(calls.borrow().len(), 2, "exactly one retry");

    // One file at a time (read_build_dir): gone is skipped, present fails.
    let gone = d.join("stf6eVPQ");
    assert_eq!(
        super::skip_if_gone::<()>(&gone, Err(nar_error(&gone))).unwrap(),
        None
    );
    assert!(super::skip_if_gone::<()>(&d.join("a"), Err(nar_error(&gone))).is_err());
    assert_eq!(super::skip_if_gone(&d.join("a"), Ok(7)).unwrap(), Some(7));
}

/// The OMP.inc edge of the LLVM rustc bootstraps (rustc 1.99.1, i686),
/// as build.ninja spells it: tablegen, then CMake's depfile transform.
#[test]
fn a_depfile_transform_source_root_too_large_to_carry_is_passed_over() {
    let cmd = "cd /b/llvm/build/include/llvm/Frontend/OpenMP && \
                   /b/llvm/build/bin/llvm-min-tblgen --gen-directive-impl \
                   -I/s/llvm/include /s/llvm/include/llvm/Frontend/OpenMP/OMP.td \
                   --write-if-changed -o OMP.inc -d OMP.inc.d && \
                   /store/cmake/bin/cmake -E cmake_transform_depfile Ninja gccdepfile \
                   /s/llvm /s/llvm/include/llvm/Frontend/OpenMP /b/llvm/build \
                   /b/llvm/build/include/llvm/Frontend/OpenMP \
                   /b/llvm/build/include/llvm/Frontend/OpenMP/OMP.inc.d \
                   /b/llvm/build/CMakeFiles/d/65eb.d";
    let args = shell_words::split(cmd).unwrap();
    let ops = super::transform_depfile_dir_operands(&args);
    let named: Vec<&str> = ops.iter().map(|&i| args[i].as_str()).collect();
    assert_eq!(
        named,
        [
            "/s/llvm",
            "/s/llvm/include/llvm/Frontend/OpenMP",
            "/b/llvm/build",
            "/b/llvm/build/include/llvm/Frontend/OpenMP"
        ],
        "the four directory operands, not the generator, format or depfiles"
    );
    let root = args.iter().position(|a| a == "/s/llvm").unwrap();
    let depfile_in = ops[3] + 1;

    let refused = || -> anyhow::Error {
        super::DataDirRefused {
            dir: "/s/llvm".into(),
        }
        .into()
    };
    assert_eq!(
        refused().to_string(),
        format!(
            "dir arg /s/llvm holds more than {} files and contains no importable \
                 python package, so it is neither a sys.path root nor a data directory \
                 this driver will carry; declare the files this edge needs as inputs, \
                 or raise DATA_DIR_CAP deliberately",
            super::DATA_DIR_CAP
        ),
        "the refusal reads as it did before it was typed"
    );
    assert!(super::transform_operand_refused(&ops, root, &refused()));
    assert!(
        super::transform_operand_refused(&ops, root, &refused().context("uploading")),
        "found through a context layer"
    );
    assert!(
        !super::transform_operand_refused(&ops, depfile_in, &refused()),
        "only an operand position"
    );
    assert!(
        !super::transform_operand_refused(&ops, root, &anyhow::anyhow!("read_dir failed")),
        "any other upload failure still aborts the edge"
    );
    assert!(super::transform_depfile_dir_operands(
        &shell_words::split("cmake -E copy a b").unwrap()
    )
    .is_empty());
}

/// The joins of catapult's project files, and of no other script.
#[test]
fn a_project_file_names_the_paths_it_joins() {
    let d = super::Scratch::new(format!("nn-join-segments-{}", std::process::id()));
    std::fs::write(
        d.join("tracing_project.py"),
        "p = os.path.join(self.root, 'third_party', \"polymer\")\nq = 'no/join'\n\
         p = os.path.join(self.root, 'third_party', \"polymer\")\nr = os.path.join(a, 'http://x')\n",
    )
    .unwrap();
    std::fs::write(d.join("other.py"), "os.path.join(a, 'no')\n").unwrap();
    assert_eq!(
        super::python_join_segments(&d).unwrap(),
        [std::path::PathBuf::from("third_party/polymer")]
    );
    assert!(super::python_join_segments(&d.join("absent")).is_err());
}
