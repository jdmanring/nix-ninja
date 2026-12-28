use super::{normalize_output, task_derivation_name, MAX_OUTPUT_NAME_LEN};
use std::path::{Path, PathBuf};

#[test]
fn slash_still_maps_to_dash() {
    assert_eq!(normalize_output("src/main.o"), "src-main.o");
}

#[test]
fn at_sign_is_sanitized() {
    // The three shapes measured in the wild: mac asset suffixes,
    // npm scope directories, gettext locale variants.
    assert_eq!(normalize_output("icon@2x.png"), "icon-2x.png");
    assert_eq!(
        normalize_output("node_modules/@babel/core/lib/index.js"),
        "node_modules--babel-core-lib-index.js"
    );
    assert_eq!(normalize_output("sr@latin.po"), "sr-latin.po");
}

#[test]
fn allowed_charset_passes_through() {
    assert_eq!(
        normalize_output("libfoo+bar_1.2-r3?x=y.so"),
        "libfoo+bar_1.2-r3?x=y.so"
    );
}

#[test]
fn leading_period_is_prefixed() {
    assert_eq!(normalize_output(".hidden.c"), "-.hidden.c");
}

#[test]
fn empty_falls_back() {
    assert_eq!(normalize_output(""), "source");
}

#[test]
fn spaces_and_unicode_are_sanitized() {
    assert_eq!(normalize_output("a b\u{e9}.c"), "a-b-.c");
}

#[test]
fn syspath_dirs_read_quoted_segments() {
    use super::python_syspath_dirs;
    use std::fs;
    let root = std::env::temp_dir().join(format!("sp-test-{}", std::process::id()));
    let tools = root.join("tools/polymer");
    let node = root.join("third_party/node");
    fs::create_dir_all(&tools).unwrap();
    fs::create_dir_all(&node).unwrap();
    fs::write(
            tools.join("css_to_wrapper.py"),
            "import sys, os\nsys.path.append(os.path.join(_HERE_PATH, '..', '..', 'third_party', 'node'))\nimport node\n",
        )
        .unwrap();
    let dirs = python_syspath_dirs(&tools).unwrap();
    assert_eq!(dirs, vec![node]);
    fs::remove_dir_all(&root).unwrap();
}

/// libcamera's mojo tools: generate.py imports the bindings generator
/// through namespace levels, and that generator splices
/// `_GetDirAbove("mojo")/tools/diagnosis` for `crbug_1001171`.
#[test]
fn a_namespace_import_reaches_the_module_whose_splice_names_get_dir_above() {
    use super::{python_dotted_import_dirs, python_syspath_dirs, Scratch};
    use std::fs;
    let root = Scratch::new(format!("nn-getdirabove-{}", std::process::id()));
    let ipc = root.join("utils/codegen/ipc");
    let bindings = ipc.join("mojo/public/tools/bindings");
    let diagnosis = ipc.join("tools/diagnosis");
    fs::create_dir_all(&bindings).unwrap();
    fs::create_dir_all(&diagnosis).unwrap();
    fs::create_dir_all(ipc.join("mojo/public/js")).unwrap();
    fs::write(
        ipc.join("generate.py"),
        "import mojo.public.tools.bindings.mojom_bindings_generator as generator\n",
    )
    .unwrap();
    fs::write(
            bindings.join("mojom_bindings_generator.py"),
            "import os\nimport sys\nsys.path.append(\n    os.path.join(_GetDirAbove(\"mojo\"), \"tools\", \"diagnosis\"))\nimport crbug_1001171\n",
        )
        .unwrap();
    fs::write(diagnosis.join("crbug_1001171.py"), "").unwrap();
    assert_eq!(
        python_dotted_import_dirs(&ipc, &ipc.join("mojo")).unwrap(),
        vec![bindings.clone()]
    );
    assert_eq!(python_syspath_dirs(&bindings).unwrap(), vec![diagnosis]);
    // A name no import descends through reaches nothing.
    assert!(python_dotted_import_dirs(&ipc, &ipc.join("tools"))
        .unwrap()
        .is_empty());
}

#[test]
fn generate_grd_cmdline_files_resolve_against_tool_root() {
    use super::generate_grd_input_files;
    use std::fs;
    let root = std::env::temp_dir().join(format!(
        "nn-grd-input-files-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let imgs = root.join("ui/webui/resources/images");
    fs::create_dir_all(&imgs).unwrap();
    fs::create_dir_all(root.join("ui/webui/resources/tools")).unwrap();
    fs::write(imgs.join("add.svg"), "<svg/>").unwrap();
    let cmd = format!(
        "python3 {r}/ui/webui/resources/tools/generate_grd.py \
             --out-grd gen/x/resources.grdp --grd-prefix webui_images \
             --root-gen-dir gen --input-files-base-dir ui/webui/resources/images \
             --input-files add.svg missing.svg --resource-path-prefix images",
        r = root.display()
    );
    let got = generate_grd_input_files(&cmd);
    // missing.svg fails the existence filter; add.svg resolves.
    assert_eq!(got, vec![imgs.join("add.svg")]);
    // No --input-files at all (the .grd aggregation edges): empty.
    assert!(generate_grd_input_files("python3 x/generate_grd.py --out-grd y").is_empty());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn resolved_lexical_stops_a_climb_at_the_root() {
    use super::resolved_lexical;
    use std::path::{Path, PathBuf};
    assert_eq!(
        resolved_lexical(Path::new("/build/../../x/a")),
        PathBuf::from("/x/a")
    );
    assert_eq!(
        resolved_lexical(Path::new("/../../../x")),
        PathBuf::from("/x")
    );
    assert_eq!(
        resolved_lexical(Path::new("/a/./b/../c")),
        PathBuf::from("/a/c")
    );
    // Relative: the leading climb is kept.
    assert_eq!(
        resolved_lexical(Path::new("a/../../x")),
        PathBuf::from("../x")
    );
}

/// A path passed over as plain is one that taking apart would give back byte
/// for byte, with nothing in it to resolve: every string of a letter, a dot
/// and a slash up to eight long, and both kinds occur.
#[test]
fn a_plain_path_is_its_own_normal_form() {
    use std::path::Component::{Normal, RootDir};
    let (mut plain, mut not) = (0, 0);
    let mut level = vec![String::new()];
    for _ in 0..8 {
        level = level
            .iter()
            .flat_map(|s| ["a", ".", "/"].map(|c| format!("{s}{c}")))
            .collect();
        for s in &level {
            let p = Path::new(s);
            let again: PathBuf = p.components().collect();
            let named = p.components().any(|c| matches!(c, Normal(_)));
            let whole = p.components().all(|c| matches!(c, Normal(_) | RootDir));
            let is_plain = named && whole && again.as_os_str() == p.as_os_str();
            assert_eq!(super::is_plain(p), is_plain, "{s}");
            match is_plain {
                true => plain += 1,
                false => not += 1,
            }
        }
    }
    assert!(plain > 100 && not > 100, "{plain} plain, {not} not");
    for s in ["/nix/store/x-y/include/a.h", "src/a.c", "a.b/c..d"] {
        assert!(super::is_plain(Path::new(s)), "{s}");
    }
}

/// The borrowed spelling is the one that taking the path apart gives, over
/// every string of a letter, a dot and a slash up to ten long.
#[test]
fn a_normal_spelling_is_what_joining_the_components_gives() {
    let mut level = vec![String::new()];
    let mut climbing = 0;
    for _ in 0..10 {
        level = level
            .iter()
            .flat_map(|s| ["a", ".", "/"].map(|c| format!("{s}{c}")))
            .collect();
        for s in &level {
            let got = super::normal_spelling(Path::new(s));
            let mut stack: Vec<std::path::Component> = Vec::new();
            for c in Path::new(s).components() {
                use std::path::Component::{CurDir, Normal, ParentDir};
                match c {
                    ParentDir if matches!(stack.last(), Some(Normal(_))) => {
                        stack.pop();
                    }
                    CurDir => {}
                    other => stack.push(other),
                }
            }
            let want: PathBuf = stack.iter().map(|c| c.as_os_str()).collect();
            assert_eq!(got.as_os_str(), want.as_os_str(), "{s}");
            climbing +=
                usize::from(s.starts_with("../") && matches!(got, std::borrow::Cow::Borrowed(_)));
        }
    }
    assert!(climbing > 100, "{climbing}");
}

#[test]
fn lexical_join_pops_parents_against_base() {
    use super::lexical_join;
    use std::path::Path;
    assert_eq!(
        lexical_join(
            Path::new("gen/ui/webui/resources/js"),
            Path::new("../../../../../../../../../../src/x.d.ts"),
        ),
        Path::new("../../../../../src/x.d.ts")
    );
    assert_eq!(
        lexical_join(Path::new("gen/a"), Path::new("b/./c")),
        Path::new("gen/a/b/c")
    );
}

/// The context HARVEST, which the arm below cannot reach: its
/// `default_100_percent` is already in the seeded list, so deleting the
/// loop that reads `context="..."` out of the document leaves it green.
/// A context the seed does not carry is the only thing that runs it, and
/// a real .grd names one wherever the build defines its own scale.
#[test]
fn a_context_absent_from_the_seed_is_harvested_from_the_document() {
    use super::grd_references;
    use std::fs;
    let dir = std::env::temp_dir().join(format!("grd-ctx-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let scaled = dir.join("custom_150_percent/flags_ui");
    fs::create_dir_all(&scaled).unwrap();
    fs::write(scaled.join("favicon.png"), b"png").unwrap();
    let grd = dir.join("res.grd");
    fs::write(
        &grd,
        r#"<grit><outputs><output context="custom_150_percent"/></outputs>
               <structure type="chrome_scaled_image" file="flags_ui/favicon.png"/></grit>"#,
    )
    .unwrap();
    let refs = grd_references(&grd).unwrap();
    assert!(
        refs.contains(&scaled.join("favicon.png")),
        "a context named only by the document was not harvested: {refs:?}"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn grd_scaled_image_resolves_through_context_dir() {
    use super::grd_references;
    use std::fs;
    let dir = std::env::temp_dir().join(format!("grd-test-{}", std::process::id()));
    let scaled = dir.join("default_100_percent/flags_ui");
    fs::create_dir_all(&scaled).unwrap();
    fs::write(scaled.join("favicon.png"), b"png").unwrap();
    fs::write(dir.join("direct.xtb"), b"xtb").unwrap();
    let grd = dir.join("res.grd");
    fs::write(
        &grd,
        r#"<grit><outputs><output context="default_100_percent"/></outputs>
               <file path="direct.xtb"/>
               <structure type="chrome_scaled_image" file="flags_ui/favicon.png"/>
               <structure type="chrome_scaled_image" file="flags_ui/absent.png"/></grit>"#,
    )
    .unwrap();
    let refs = grd_references(&grd).unwrap();
    assert!(refs.contains(&dir.join("direct.xtb")));
    assert!(refs.contains(&scaled.join("favicon.png")));
    assert_eq!(refs.len(), 2, "absent file must not be invented: {refs:?}");
    fs::remove_dir_all(&dir).unwrap();
}

/// A generated grd's bytes live in the store, its members in the tree:
/// both readers join against the grd's tree place, never the realised
/// copy's directory. Joining against the copy found nothing beside it
/// and carried no member; joining against an absolute spelling matched
/// no graph node. The second argument decides the base in both calls.
#[test]
fn a_realised_grd_resolves_its_members_against_the_tree() {
    use super::{grd_reference_candidates_at, grd_references_at};
    use std::fs;
    let base = std::env::temp_dir().join(format!("grd-at-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let tree = base.join("tree/gen/frontend");
    let member = tree.join("Images/x.svg.compressed");
    fs::create_dir_all(member.parent().unwrap()).unwrap();
    fs::write(&member, b"compressed").unwrap();
    let realised = base.join("store/realised.grd");
    fs::create_dir_all(realised.parent().unwrap()).unwrap();
    fs::write(
        &realised,
        r#"<grit><structure><file path="Images/x.svg.compressed"/></structure></grit>"#,
    )
    .unwrap();
    let place = tree.join("res.grd");

    let refs = grd_references_at(&realised, &place).unwrap();
    assert_eq!(refs, vec![member.clone()]);
    // The copy's own directory names no member: this is the empty
    // outcome the store-joined first attempt produced on the real edge.
    let none = grd_references_at(&realised, &realised).unwrap();
    assert!(
        none.is_empty(),
        "store-joined refs must stay empty: {none:?}"
    );

    let cands = grd_reference_candidates_at(&realised, &place).unwrap();
    assert!(
        cands.contains(&member),
        "candidate must name the tree member: {cands:?}"
    );
    assert!(
        cands.iter().all(|c| !c.starts_with(base.join("store"))),
        "no candidate may join against the realised copy: {cands:?}"
    );
    fs::remove_dir_all(&base).unwrap();
}

/// A manifest value is joined against the GRD'S place, never the build
/// root or the filesystem root. An absolute value discards the base and
/// a long climb pops every component of it, so either names a file
/// outside the tree. Both are dropped rather than joined.
#[test]
fn a_grd_candidate_never_escapes_the_grd_directory() {
    use super::grd_reference_candidates_at;
    use std::fs;
    let base = std::env::temp_dir().join(format!("grd-esc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let grd = base.join("res.grd");
    fs::write(
        &grd,
        r#"<grit>
                 <structure file="Images/ok.svg.compressed"/>
                 <structure file="/abs/escape.svg.compressed"/>
                 <structure file="../../../../../../../../outside.svg.compressed"/>
               </grit>"#,
    )
    .unwrap();

    let cands = grd_reference_candidates_at(&grd, &grd).unwrap();
    assert_eq!(
        cands,
        vec![base.join("Images/ok.svg.compressed")],
        "absolute and climbing values must be dropped: {cands:?}"
    );
    fs::remove_dir_all(&base).unwrap();
}

// ---- the store-name length cap -------------------------------------
//
// wayland-protocols 1.45 has five test objects whose ninja output path is
// 228 characters, because meson names a generated test object after the
// protocol XML twice. The driver reported `invalid name length`, emitted
// no derivation, and failed the package.

/// The package's own shape, at its own length.
fn wayland_protocols_object() -> String {
    let stem = "test-build-pedantic-unstable_keyboard_shortcuts_inhibit_\
                    keyboard_shortcuts_inhibit_unstable_v1_xml";
    let stem: String = stem.split_whitespace().collect();
    format!("tests/{stem}.p/meson-generated_.._{stem}.c.o")
}

#[test]
fn a_name_within_the_budget_is_untouched() {
    // The emission property, and the reason this fix re-keys nothing that
    // builds today. Exactly at the budget must pass through byte for byte.
    let at = "a".repeat(MAX_OUTPUT_NAME_LEN);
    assert_eq!(normalize_output(&at), at);
    let under = "b".repeat(MAX_OUTPUT_NAME_LEN - 1);
    assert_eq!(normalize_output(&under), under);
}

#[test]
fn an_over_long_name_is_folded_under_the_budget() {
    let path = wayland_protocols_object();
    assert!(
        path.len() > MAX_OUTPUT_NAME_LEN,
        "fixture must exceed the budget, got {}",
        path.len()
    );
    let name = normalize_output(&path);
    assert!(
        name.len() <= MAX_OUTPUT_NAME_LEN,
        "folded name is {} chars",
        name.len()
    );
}

#[test]
fn the_composed_name_is_accepted_by_the_real_validator() {
    // The wiring test. Every assertion above is against this module's own
    // copy of the cap; this one runs the name through the validator that
    // actually refused the package, composed the way `OutputPathName`
    // composes it for a non-default output. A cap that moves upstream
    // fails here rather than in a round.
    use harmonia_store_path::StorePathName;
    let name = normalize_output(&wayland_protocols_object());
    for drv in ["ninja-build", "ninja-build.drv"] {
        let composed = format!("{drv}-{name}");
        assert!(
            composed.parse::<StorePathName>().is_ok(),
            "{drv}: {} chars refused",
            composed.len()
        );
    }
    // And the output name itself, which is what OutputName::from_str took.
    assert!(name.parse::<StorePathName>().is_ok());
}

#[test]
fn a_task_derivation_is_named_after_its_first_output() {
    use std::path::Path;
    let o = Path::new("src/CMakeFiles/t.dir/index.cpp.o");
    let longest = normalize_output("src/CMakeFiles/t.dir/index.cpp.o").len();
    assert_eq!(
        task_derivation_name(Some(o), longest),
        "ninja-build-index.cpp.o"
    );
    // The store's charset, mapped as output names are.
    let odd = Path::new("gen/a file#1.h");
    assert_eq!(
        task_derivation_name(Some(odd), 14),
        "ninja-build-a-file-1.h"
    );
    // A leading dot is inside the name, which starts with the marker.
    assert_eq!(
        task_derivation_name(Some(Path::new(".stamp")), 6),
        "ninja-build-.stamp"
    );
    assert_eq!(task_derivation_name(None, 0), "ninja-build");
    assert_eq!(task_derivation_name(Some(Path::new("/")), 0), "ninja-build");
}

#[test]
fn every_name_hung_off_a_task_derivation_name_fits_the_store() {
    use std::path::Path;
    // The wiring test for the name, as the one above is for output names:
    // each name composed from it, the way the store composes it, through
    // the real validator, for every output-name length the fold allows.
    use harmonia_store_path::StorePathName;
    let long = format!("{}.cpp.o", "x".repeat(300));
    for len in 0..=MAX_OUTPUT_NAME_LEN {
        let out = "o".repeat(len.max(1));
        let name = task_derivation_name(Some(Path::new(&long)), len);
        assert!(name.starts_with("ninja-build"), "{name}");
        for composed in [
            format!("{name}.drv"),
            format!("{name}-{out}"),
            format!("{name}.drv.drv"),
            format!("{name}.drv-{out}"),
            format!("drv-{name}.json"),
        ] {
            assert!(
                composed.parse::<StorePathName>().is_ok(),
                "output length {len}: {} chars refused",
                composed.len()
            );
        }
        if let Some(tail) = name.strip_prefix("ninja-build-") {
            assert!(long.ends_with(tail), "cut from the wrong end: {name}");
        }
    }
    // The longest output leaves no room: the bare marker, as budgeted.
    assert_eq!(
        task_derivation_name(Some(Path::new(&long)), MAX_OUTPUT_NAME_LEN),
        "ninja-build"
    );
    // An output of the usual length keeps the extension.
    assert!(task_derivation_name(Some(Path::new(&long)), 60).ends_with(".cpp.o"));
    // A short output leaves room for the whole file name.
    assert_eq!(
        task_derivation_name(Some(Path::new("a/b.o")), 5),
        "ninja-build-b.o"
    );
}

#[test]
fn two_long_paths_sharing_a_prefix_do_not_collide() {
    // Truncation alone would merge these. meson's doubled naming means the
    // shared part is the PREFIX, so the digest is what separates them, and
    // it is taken over the full original path.
    let stem = "x".repeat(200);
    let a = format!("{stem}/one.c.o");
    let b = format!("{stem}/two.c.o");
    let na = normalize_output(&a);
    let nb = normalize_output(&b);
    assert_ne!(na, nb, "two distinct long paths folded to one name");
    assert!(na.len() <= MAX_OUTPUT_NAME_LEN && nb.len() <= MAX_OUTPUT_NAME_LEN);
}

#[test]
fn two_long_paths_that_normalize_alike_still_separate() {
    // The map to the store charset is many to one, so a space and a dash
    // in one position give the same name. Short names are allowed to
    // collide that way and the content hash separates the store paths.
    // A folded name cannot rely on that, because the digest is the only
    // thing carrying the difference, so it is taken over the original
    // path. A mutant digesting the normalized name survives every other
    // test in this module and is caught here.
    let stem = "x".repeat(200);
    let spaced = format!("{stem}/a b.c.o");
    let dashed = format!("{stem}/a-b.c.o");
    assert_ne!(spaced, dashed, "the originals must differ");
    assert_eq!(
        normalize_output(&spaced[..40]),
        normalize_output(&dashed[..40]),
        "the fixture must be a genuine many-to-one pair once normalized"
    );
    assert_ne!(
        normalize_output(&spaced),
        normalize_output(&dashed),
        "two distinct paths folded to one name"
    );
}

#[test]
fn a_long_path_with_multibyte_characters_does_not_split_a_boundary() {
    // The fold slices by byte. That is sound only because the map above
    // emits one ASCII `-` per non-ASCII char, and this is what holds it:
    // a naive slice of the original would panic mid-character.
    let path = format!("{}/x.c.o", "\u{e9}\u{4e2d}".repeat(120));
    let name = normalize_output(&path);
    assert!(name.len() <= MAX_OUTPUT_NAME_LEN);
    assert!(name.is_ascii(), "normalize_output must emit ASCII");
}

/// Over every string of a letter, a dot and a slash up to eight long: the
/// climbs counted, and no path under a directory missed by its first bytes.
#[test]
fn a_path_under_a_directory_begins_with_its_name() {
    use super::{begins_with, leading_parent_components};
    let mut level = vec![String::new()];
    let (mut climbs, mut under) = (0, 0);
    for _ in 0..8 {
        level = level
            .iter()
            .flat_map(|s| ["a", ".", "/"].map(|c| format!("{s}{c}")))
            .collect();
        for s in &level {
            let p = Path::new(s);
            let up = p
                .components()
                .take_while(|c| *c == std::path::Component::ParentDir)
                .count();
            assert_eq!(leading_parent_components(p), up, "{s}");
            climbs += up;
            if p.strip_prefix(".a").is_ok() {
                assert!(begins_with(p, ".a"), "{s}");
                under += 1;
            }
        }
    }
    assert!(climbs > 100 && under > 100, "{climbs} {under}");
}

/// A target is of the project where its first component, once resolved, is the
/// base's: every absolute and relative path of up to seven characters.
#[test]
fn a_target_is_judged_where_it_lands() {
    use std::path::Component::Normal;
    let base = Path::new("/a/b");
    let (mut within, mut outside) = (0, 0);
    let mut level = vec![String::new()];
    for _ in 0..7 {
        level = level
            .iter()
            .flat_map(|s| ["a", "b", ".", "/"].map(|c| format!("{s}{c}")))
            .collect();
        for s in &level {
            let resolved = super::lexical_join(Path::new(""), Path::new(s));
            let first = resolved.components().find_map(|c| match c {
                Normal(n) => Some(n.to_owned()),
                _ => None,
            });
            let want = first.is_some_and(|n| n == "a");
            assert_eq!(super::same_project_tree(base, Path::new(s)), want, "{s}");
            within += usize::from(want);
            outside += usize::from(!want);
        }
    }
    assert!(within > 100 && outside > 100, "{within} {outside}");
}

/// Cutting text gives what taking the joined path apart does, wherever it
/// answers, and it answers for a climb and for a path in the directory.
#[test]
fn a_join_by_text_is_the_join_taken_apart() {
    use std::path::{Path, PathBuf};
    let pieces = ["../", "..", ".", "/", "a", "b.h", ".c"];
    let mut to = PathBuf::from("left over");
    let mut answered = 0;
    let mut paths = vec![String::new()];
    for _ in 0..6 {
        paths = paths
            .iter()
            .flat_map(|p| pieces.map(|piece| format!("{p}{piece}")))
            .collect();
        for p in &paths {
            for dir in ["/", "/b", "/b/d", "/b/d/e.f"].map(Path::new) {
                if !(super::is_plain(dir) && super::joined_by_text(dir, Path::new(p), &mut to)) {
                    continue;
                }
                let want = super::normalize_build_path_lexical(&dir.join(p));
                assert_eq!(to.as_os_str(), want.as_os_str(), "{dir:?} {p:?}");
                answered += 1;
            }
        }
    }
    assert!(answered > 1000, "{answered}");
    for p in ["../src/a.h", "g/a.h", "/s/a.h"] {
        assert!(
            super::joined_by_text(Path::new("/b/d"), Path::new(p), &mut to),
            "{p}"
        );
    }
}
