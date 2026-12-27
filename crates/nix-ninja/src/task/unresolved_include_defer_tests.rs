/// The stall line is the only heartbeat that can fire for a resolve that
/// never returns, so its conditions are pinned here rather than left to a
/// 30-second wall clock nobody can run in a suite. Each arm is a state the
/// watchdog really meets: idle between resolves (zero start, generations
/// kept rising), a resolve that already printed its one line, and a
/// resolve younger than the threshold. The last arm is the round of
/// 2026-10-25 read back at its own layer: the only legal production
/// sequence that reaches the announcement twice uses two generations,
/// because the drop never resets them. A mutant that resets the
/// generation on drop would keep that sequence legal and must die on the
/// comment below naming the breakage, not on this test going red.
#[test]
fn a_resolve_is_announced_once_when_it_overruns() {
    use super::resolve_stall_due;
    const T: u64 = super::RESOLVE_STALL_MS;
    // Positive: running for exactly the threshold, not yet announced.
    assert!(resolve_stall_due(100 + T, 100, 1, 0));
    // Positive: well past it.
    assert!(resolve_stall_due(T + 600_000, 1_000, 7, 3));
    // Idle: no resolve in flight, so a stale start must not speak, even
    // when earlier generations overran and were announced.
    assert!(!resolve_stall_due(T * 10, 0, 0, 0));
    assert!(!resolve_stall_due(T * 10, 0, 5, 4));
    // Already announced for THIS resolve: one line per resolve.
    assert!(!resolve_stall_due(T * 10, 100, 7, 7));
    // Younger than the threshold.
    assert!(!resolve_stall_due(100 + T - 1, 100, 1, 0));
    // A later resolve is a new subject even though an earlier one spoke.
    assert!(resolve_stall_due(100 + T, 100, 8, 7));
}

/// A PHASE CHANGE MUST REACH THE LINE, which is the half that failed
/// tonight: the watchdog printed once at 30 s naming the section it was
/// in then, and the phase it was actually stuck in was never named. This
/// drives the real `resolve_section` and reads it back through the same
/// lock the watchdog reads, so a section set anywhere in the resolve is
/// what the line prints.
#[test]
fn a_section_set_during_a_resolve_is_what_the_line_reports() {
    let _g = super::RESOLVE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    super::resolve_section("upload: discovered includes");
    let read = super::RESOLVE_SECTION
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    assert_eq!(read, "upload: discovered includes");
    let line = super::resolve_stall_line("edge.o", read, 90_000);
    assert!(
        line.contains("[section: upload: discovered includes]"),
        "{line}"
    );
    assert!(line.contains("after 90 s"), "{line}");
    // Negative control: a different section must not be reported.
    assert!(
        !line.contains("[section: grd]"),
        "the line names one section"
    );
}

/// A LINE ABOUT A RESOLVE MUST NAME THE EDGE. 137 identical
/// `Unsupported compiler` lines in one round could not be attributed to
/// any edge, argv or rule, so the next round names it. This pins the
/// clause in both directions: a caller with a label gains one, a caller
/// without stays a single format rather than emitting a dangling paren.
#[test]
fn an_edge_label_appears_only_when_the_caller_has_one() {
    assert_eq!(super::edge_clause("obj/x.o"), " (edge: obj/x.o)");
    assert_eq!(super::edge_clause(""), "");
    let with = format!(
        "computed include unresolvable by scan and the preprocessor fallback \
             failed (Unsupported compiler: py){}",
        super::edge_clause("obj/x.o")
    );
    assert!(with.contains("(edge: obj/x.o)"), "{with}");
    let without = format!(
        "computed include unresolvable by scan and the preprocessor fallback \
             failed (Unsupported compiler: py){}",
        super::edge_clause("")
    );
    assert!(!without.contains("edge:"), "{without}");
}

#[test]
fn a_stall_line_names_the_edge_and_its_section() {
    let line = super::resolve_stall_line("edge.o", "grd", 42_000);
    assert_eq!(
        line,
        "nix-ninja: resolve still running for edge.o \
             after 42 s (no derivation emitted yet) [section: grd]"
    );
}

/// A GENERATION IS SPENT ONCE. `resolve_watch` takes a fresh generation per
/// resolve and `ResolveWatch::drop` clears only the start, so the pair
/// (announced, next generation) can never collide. This test walks that
/// pair across a sequence of resolves through the real atomics and the
/// real `resolve_watch`/drop, which is the layer a predicate-only test
/// cannot reach: the mutant that resets the generation on drop leaves
/// every arm of `a_resolve_is_announced_once_when_it_overruns` green and
/// fails here on the second overrun.
#[test]
fn a_resolve_that_overruns_after_another_is_announced_too() {
    use std::sync::atomic::Ordering;
    let _g = super::RESOLVE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let seen = |label: &str| {
        let watch = super::resolve_watch(label);
        let gen = super::RESOLVE_GEN.load(Ordering::Relaxed);
        assert_ne!(
            super::RESOLVE_STARTED_MS.load(Ordering::Relaxed),
            0,
            "arming starts a resolve"
        );
        // Pretend the watchdog ticked and printed for this generation.
        super::RESOLVE_SAID.lock().unwrap().0 = gen;
        drop(watch);
        assert_eq!(
            super::RESOLVE_STARTED_MS.load(Ordering::Relaxed),
            0,
            "the drop leaves no resolve in flight"
        );
        gen
    };
    let first = seen("first.cc.o");
    let second = seen("second.cc.o");
    assert_ne!(
        first, second,
        "a generation is spent once: reusing it would silence every \
             resolve after the first that overruns"
    );
    // The resolve after an announced one runs against one MORE generation
    // than announcement, which is exactly the state the reset-on-drop
    // mutant cannot reach: it would hand this resolve the OLD announced
    // generation, and the predicate's `gen != announced` arm would refuse
    // its one line.
    assert!(
        super::resolve_stall_due(100 + super::RESOLVE_STALL_MS, 100, second, first,),
        "the resolve after an announced one is still announceable"
    );
    // Leave the statics as the suite found them: idle.
    super::RESOLVE_STARTED_MS.store(0, Ordering::Relaxed);
}

/// Once announced, a resolve is announced again when it changes its section,
/// not while it stays in one, and not once it has ended.
#[test]
fn a_resolve_is_announced_again_in_its_next_section() {
    use std::sync::atomic::Ordering;
    let _g = super::RESOLVE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let said = || *super::RESOLVE_SAID.lock().unwrap();
    let watch = super::resolve_watch("edge.o");
    let gen = super::RESOLVE_GEN.load(Ordering::Relaxed);
    super::resolve_section("worklist");
    let before = said();
    super::resolve_tick();
    assert_eq!(said(), before, "it has only begun");
    *super::RESOLVE_SAID.lock().unwrap() = (gen, "records");
    super::resolve_tick();
    assert_eq!(said(), (gen, "worklist"));
    drop(watch);
    super::resolve_section("upload");
    super::resolve_tick();
    assert_eq!(said(), (gen, "worklist"), "it has ended");
}

use super::{defer_walk, find_unresolved_miss, producer_index_of, DeferMiss, ProducerIndex};

/// mesa 26.3.2's `nvkcl.spv` edge, argv as its task drv carried it:
/// `mesa_clc` compiles two `.cl` files, `--` then clang's flags, and
/// `nvk_copy_indirect.cl` includes `nv_push_cl90b5.h`, which another
/// edge writes and only the absolute `-I<build>/src/nouveau/headers`
/// reaches. The edge does not declare it.
#[test]
fn a_clc_include_through_an_absolute_build_dir_root_defers() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-clc-{}", std::process::id()));
    let root = d.join("source");
    let build = root.join("build");
    let cl = root.join("src/nouveau/vulkan/cl");
    std::fs::create_dir_all(&cl).unwrap();
    std::fs::create_dir_all(root.join("src/nouveau/headers")).unwrap();
    std::fs::create_dir_all(build.join("src/nouveau/headers")).unwrap();
    std::fs::write(
        cl.join("nvk_copy_indirect.cl"),
        "#include \"nv_push_cl90b5.h\"\n",
    )
    .unwrap();
    let g = graph_of(
            "rule gen\n  command = gen $out\n\
             build src/nouveau/headers/nv_push_cl90b5.h src/nouveau/headers/nv_push_cl90b5.c: gen\n",
        );
    let fid = g
        .files
        .lookup("src/nouveau/headers/nv_push_cl90b5.h")
        .unwrap();
    let idx = producer_index_of(&g);
    let r = root.display();
    let cmd = format!(
            "{b}/src/compiler/clc/mesa_clc -o src/nouveau/vulkan/nvkcl.spv --depfile src/nouveau/vulkan/nvkcl.spv.d ../src/nouveau/vulkan/cl/nvk_copy_indirect.cl -- -I{r}/src/compiler/libcl -I{r}/src/nouveau/vulkan/. -I{r}/src -I{r}/src/nouveau/headers -I{b}/src/nouveau/headers -cl-std=cl2.0",
            b = build.display()
        );
    std::env::set_current_dir(&build).unwrap();
    let got = first_miss(
        &idx,
        &[PathBuf::from(
            "../src/nouveau/vulkan/cl/nvk_copy_indirect.cl",
        )],
        &cmd,
        &build,
        None,
        &[],
    );
    std::env::set_current_dir(prev).unwrap();
    let miss = got.expect("the undeclared generated header must defer");
    assert_eq!(miss.fids, vec![fid]);
}

/// The miss walk keeps seeds first, then scanned includes in first-
/// occurrence order, minus store paths. The ORDER is the contract:
/// deferral names the first confirmed miss, so a dedup that reorders
/// changes which header a task waits on.
#[test]
fn defer_walk_keeps_first_occurrence_order() {
    let store = Path::new("/nix/store");
    let files = ["a.cpp", "b.h"].map(PathBuf::from);
    let includes = ["b.h", "c.h", "/nix/store/hash-x/d.h", "c.h", "a.cpp"].map(PathBuf::from);
    let walk = defer_walk(&files, &includes, store);
    assert_eq!(walk, ["a.cpp", "b.h", "c.h"].map(Path::new));
}

/// The negative control for the quadratic: 60k includes must dedup in
/// well under the ~30 s `Vec::contains` pays for them (1.8B component
/// comparisons at >=15 ns each on this tree's paths). The margin is
/// 100x against machine variance either way: the set answers in
/// milliseconds, the linear scan cannot answer in under 10 s on any
/// machine this suite runs on.
#[test]
fn defer_walk_dedup_is_not_quadratic() {
    let store = Path::new("/nix/store");
    let files = vec![PathBuf::from("tu.cpp")];
    let includes: Vec<PathBuf> = (0..60_000)
        .map(|i| PathBuf::from(format!("gen/dir/file{i}.h")))
        .collect();
    let start = std::time::Instant::now();
    let walk = defer_walk(&files, &includes, store);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(10),
        "defer_walk took {:?} for 60k includes",
        start.elapsed()
    );
    assert_eq!(walk.len(), 60_001);
}

/// The first candidate the detector returns, the form these tests assert.
fn first_miss(
    idx: &ProducerIndex,
    files: &[PathBuf],
    cmdline: &str,
    build_dir: &Path,
    vp: Option<&dyn deps_infer::c_include_parser::Files>,
    carried: &[PathBuf],
) -> Option<DeferMiss> {
    let files = super::with_scans(
        defer_walk(files, &files[..0], Path::new("/nix/store")),
        &[],
        vp,
    );
    find_unresolved_miss(idx, &files, cmdline, build_dir, vp, carried)
        .into_iter()
        .next()
}
use deps_infer::c_include_parser;
use rustc_hash::FxHashMap as HashMap;
use std::path::{Path, PathBuf};

fn graph_of(text: &str) -> n2::graph::Graph {
    // Via Loader rather than n2::load::parse: inside load.rs that name
    // is shadowed by the private `parse` module it imports, so the
    // free function is not reachable from outside the crate.
    let mut loader = n2::load::Loader::new();
    let content = format!("{text}\0");
    loader
        .parse(std::path::PathBuf::from("build.ninja"), &content)
        .unwrap();
    loader.graph
}

/// A producer index whose only tree is `include/QtWidgets`, as the
/// Widgets syncqt edge declares it: the tree rides its declared file
/// outputs, and the representative is the smallest one.
fn qt_widgets_index() -> (ProducerIndex, n2::graph::FileId) {
    let g = graph_of(
            "rule syncqt\n  command = syncqt $out\n\
             build src/widgets/Widgets_syncqt_timestamp include/QtWidgets/QtWidgetsVersion include/QtWidgets/QtWidgets: syncqt\n\
             rule cc\n  command = gcc -c $in -o $out\n\
             build main.o: cc main.cpp\n",
        );
    let rep = g
        .files
        .lookup("include/QtWidgets/QtWidgetsVersion")
        .unwrap();
    let idx = ProducerIndex::new(
        Default::default(),
        [("include/QtWidgets".to_string(), rep)]
            .into_iter()
            .collect(),
    );
    (idx, rep)
}

/// The gtk3 fixture, argv as its task drv carried it: the TU includes
/// `QtWidgets/QWidget` by angle, reachable only through
/// `-I<build>/include`, where the Widgets syncqt tree lands. The
/// header is absent - the producer is unordered - so the scan cannot
/// resolve it and the index must.
fn gtk_fixture(d: &super::Scratch) -> (PathBuf, String) {
    let build = d.join("build");
    let src = d.join("src");
    std::fs::create_dir_all(build.join("include")).unwrap();
    std::fs::create_dir_all(&src).unwrap();
    let tu = src.join("main.cpp");
    std::fs::write(&tu, "#include <QtWidgets/QWidget>\nint main(){return 0;}\n").unwrap();
    let cmd = format!(
        "c++ -DQT_CORE_LIB -I{}/include -c {} -o main.o",
        build.display(),
        tu.display()
    );
    (tu, cmd)
}

/// POSITIVE, TREE ARM: an unresolved `QtWidgets/QWidget` spelling
/// inside the indexed `include/QtWidgets` tree defers, naming the
/// tree's representative fid.
#[test]
fn an_unresolved_spelling_inside_an_indexed_tree_defers() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-gtk3-{}", std::process::id()));
    let (tu, cmd) = gtk_fixture(&d);
    std::env::set_current_dir(d.join("build")).unwrap();
    let (idx, rep) = qt_widgets_index();
    let build = d.join("build");
    let got = first_miss(&idx, &[tu], &cmd, &build, None, &[]);
    std::env::set_current_dir(prev).unwrap();
    let miss = got.expect("the unordered tree header must defer");
    assert_eq!(miss.fids, vec![rep]);
    assert_eq!(miss.header, "QtWidgets/QWidget");
}

/// What the walk read of a file stands in for reading it again: handed the
/// unit's own directives the answer is the one above, and handed those of an
/// empty file for the unit there is nothing to miss, so the file itself was
/// not read.
#[test]
fn the_walks_reading_of_a_file_is_the_one_searched() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-walked-{}", std::process::id()));
    let (tu, cmd) = gtk_fixture(&d);
    let empty = d.join("empty.cpp");
    std::fs::write(&empty, "int main(){return 0;}\n").unwrap();
    std::env::set_current_dir(d.join("build")).unwrap();
    let (idx, rep) = qt_widgets_index();
    let build = d.join("build");
    // A second file before the unit, so each reading has to find its own.
    let files = [empty.clone(), tu.clone()];
    let search = |read_at: &Path| {
        let read = |p: &Path| c_include_parser::scan_directives(p).unwrap();
        let (of_empty, of_unit) = (read(&empty), read(read_at));
        let walked = [(&*empty, &of_empty), (&*tu, &of_unit)];
        let walk = files.iter().map(PathBuf::as_path).collect();
        let files = super::with_scans(walk, &walked, None);
        find_unresolved_miss(&idx, &files, &cmd, &build, None, &[])
    };
    let (own, other) = (search(&tu), search(&empty));
    std::env::set_current_dir(prev).unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].fids, vec![rep]);
    assert!(other.is_empty(), "the unit was read again: {}", other.len());
}

/// NEGATIVE CONTROL, SAME SHAPE, DIFFERENT ANSWER: the same argv, but
/// the shadow header sits in an earlier include dir the task carries,
/// so the spelling resolves on disk and nothing defers.
#[test]
fn a_spelling_resolved_by_an_earlier_include_dir_is_not_a_miss() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-shadow-{}", std::process::id()));
    let build = d.join("build");
    let sys = d.join("sys");
    let src = d.join("src");
    std::fs::create_dir_all(sys.join("QtWidgets")).unwrap();
    std::fs::create_dir_all(build.join("include")).unwrap();
    std::fs::create_dir_all(&src).unwrap();
    // A stand-in the earlier dir resolves: QWidget exists HERE.
    std::fs::write(sys.join("QtWidgets/QWidget"), "#pragma once\n").unwrap();
    let tu = src.join("main.cpp");
    std::fs::write(&tu, "#include <QtWidgets/QWidget>\nint main(){return 0;}\n").unwrap();
    let cmd = format!(
        "c++ -DQT_CORE_LIB -I{} -I{}/include -c {} -o main.o",
        sys.display(),
        build.display(),
        tu.display()
    );
    std::env::set_current_dir(&build).unwrap();
    let (idx, _) = qt_widgets_index();
    let got = first_miss(&idx, &[tu], &cmd, &build, None, &[]);
    std::env::set_current_dir(prev).unwrap();
    assert!(got.is_none(), "the shadowed header resolves, so no miss");
}

/// NEGATIVE CONTROL: a system header with no index hit defers nothing,
/// even unresolved.
#[test]
fn an_unresolved_system_header_with_no_index_hit_defers_nothing() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-sys-{}", std::process::id()));
    let build = d.join("build");
    let src = d.join("src");
    std::fs::create_dir_all(build.join("include")).unwrap();
    std::fs::create_dir_all(&src).unwrap();
    let tu = src.join("main.cpp");
    std::fs::write(&tu, "#include <stdio.h>\nint main(){return 0;}\n").unwrap();
    let cmd = format!(
        "c++ -I{}/include -c {} -o main.o",
        build.display(),
        tu.display()
    );
    std::env::set_current_dir(&build).unwrap();
    let (idx, _) = qt_widgets_index();
    // No `stdio.h` producer is indexed. Whether or not the host header
    // resolves, the index answers nothing: the ordinary failure stands.
    let got = first_miss(&idx, &[tu], &cmd, &build, None, &[]);
    std::env::set_current_dir(prev).unwrap();
    assert!(got.is_none());
}

/// POSITIVE, EXACT-FILE ARM: libsecret's `secret-enum-types.h`,
/// produced by the mkenums edge and reached through `-Ilibsecret`.
/// The argv spells the flatpak shape too (`-Iapp` reaching
/// `flatpak-permission-dbus-generated.h`): a declared output of an
/// unordered edge, included by quoted spelling from a header the task
/// carries. The header is absent, so the scan cannot resolve it and
/// the index must.
#[test]
fn an_unresolved_spelling_matching_a_produced_file_defers() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-enum-{}", std::process::id()));
    let build = d.join("build");
    std::fs::create_dir_all(build.join("libsecret")).unwrap();
    let tu = build.join("libsecret/test.c");
    std::fs::write(
        &tu,
        "#include \"secret-enum-types.h\"\nint x(){return 0;}\n",
    )
    .unwrap();
    std::fs::write(build.join("libsecret/secret.h"), "#pragma once\n").unwrap();
    let cmd = format!(
        "gcc -Ilibsecret/test.p -Ilibsecret -I../libsecret -c {} -o test.o",
        tu.display()
    );
    std::env::set_current_dir(&build).unwrap();
    let g = graph_of(
        "rule mkenums\n  command = glib-mkenums $in > $out\n\
             build libsecret/secret-enum-types.h: mkenums libsecret/secret.h\n",
    );
    let fid = g.files.lookup("libsecret/secret-enum-types.h").unwrap();
    let idx = ProducerIndex::new(
        [("libsecret/secret-enum-types.h".to_string(), fid)]
            .into_iter()
            .collect(),
        Default::default(),
    );
    let got = first_miss(&idx, std::slice::from_ref(&tu), &cmd, &build, None, &[]);
    std::env::set_current_dir(prev).unwrap();
    let miss = got.expect("the unordered generated header must defer");
    assert_eq!(miss.fids, vec![fid]);
    assert_eq!(miss.header, "secret-enum-types.h");
}

/// `#include_next` goes on past the copy that asks: the wrapper in `wrap/` is
/// on disk and first on the path, and the generated header it wraps is the
/// miss. A plain include of the same name stops at the wrapper.
#[test]
fn a_generated_header_behind_a_wrapper_defers() {
    let d = super::Scratch::new(format!("nn-defer-next-{}", std::process::id()));
    let build = d.join("build");
    std::fs::create_dir_all(build.join("wrap")).unwrap();
    let wrapper = build.join("wrap/conf.h");
    std::fs::write(&wrapper, "#include_next <conf.h>\n").unwrap();
    let tu = build.join("t.c");
    std::fs::write(&tu, "#include <conf.h>\n").unwrap();
    let cmd = format!("gcc -I{0}/wrap -I{0}/gen -c t.c -o t.o", build.display());
    let g = graph_of("rule gen\n  command = gen $out\nbuild gen/conf.h: gen\n");
    let fid = g.files.lookup("gen/conf.h").unwrap();
    let idx = ProducerIndex::new(
        [("gen/conf.h".to_string(), fid)].into_iter().collect(),
        Default::default(),
    );
    let miss = |f: PathBuf| first_miss(&idx, &[f], &cmd, &build, None, &[]);
    assert_eq!(miss(wrapper).map(|m| m.fids), Some(vec![fid]));
    assert!(miss(tu).is_none(), "the wrapper answers a plain include");
}

/// VIRTUAL MAP: a spelling the task already carries through its
/// identity virtual map is resolved, not a miss. This is the polarity
/// the byte-identity guarantee rests on: declared inputs never defer.
#[test]
fn a_spelling_the_task_already_carries_is_not_a_miss() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-carried-{}", std::process::id()));
    let build = d.join("build");
    std::fs::create_dir_all(build.join("libsecret")).unwrap();
    let tu = build.join("libsecret/test.c");
    std::fs::write(
        &tu,
        "#include \"secret-enum-types.h\"\nint x(){return 0;}\n",
    )
    .unwrap();
    // The header EXISTS here, and the virtual map declares it: the
    // scan resolves it, so the index is never consulted.
    std::fs::write(
        build.join("libsecret/secret-enum-types.h"),
        "#pragma once\n",
    )
    .unwrap();
    let cmd = format!(
        "gcc -Ilibsecret/test.p -Ilibsecret -I../libsecret -c {} -o test.o",
        tu.display()
    );
    std::env::set_current_dir(&build).unwrap();
    let g = graph_of(
        "rule mkenums\n  command = glib-mkenums $in > $out\n\
             build libsecret/secret-enum-types.h: mkenums libsecret/secret.h\n",
    );
    let fid = g.files.lookup("libsecret/secret-enum-types.h").unwrap();
    let idx = ProducerIndex::new(
        [("libsecret/secret-enum-types.h".to_string(), fid)]
            .into_iter()
            .collect(),
        Default::default(),
    );
    let mut vp: HashMap<PathBuf, PathBuf> = HashMap::default();
    let rel = PathBuf::from("libsecret/secret-enum-types.h");
    vp.insert(rel.clone(), rel);
    let got = first_miss(
        &idx,
        std::slice::from_ref(&tu),
        &cmd,
        &build,
        Some(&vp),
        &[],
    );
    std::env::set_current_dir(prev).unwrap();
    assert!(got.is_none(), "a carried header resolves, so no miss");
}

/// THE NEW-IDS FILTER, the byte-identity half: a deferral whose fids
/// the task already carries answers nothing new, so the ordinary
/// emission stands. Run on the production predicate, not a copy:
/// `DeferMiss::new_ids` against a `Build` the loader parsed.
#[test]
fn a_deferral_the_task_already_carries_adds_nothing() {
    let g = graph_of(
        "rule mkenums\n  command = glib-mkenums $in > $out\n\
             build gen.h: mkenums src.h\n\
             rule cc\n  command = gcc -c $in -o $out\n\
             build a.o: cc a.c | gen.h\n",
    );
    let gen = g.files.lookup("gen.h").unwrap();
    let consumer = g.files.by_id[g.files.lookup("a.o").unwrap()].input.unwrap();
    let defer = DeferMiss {
        fids: vec![gen],
        header: "gen.h".to_string(),
        at: PathBuf::new(),
    };
    // `a.o` already carries `gen.h` as an order-only input.
    assert!(defer.new_ids(&g.builds[consumer]).is_empty());
}

/// THE NEW-IDS FILTER, POSITIVE HALF: a deferral naming a fid the edge
/// does NOT carry returns it, sorted and deduplicated. The mutant this
/// catches returns empty unconditionally (or skips the have-filter),
/// which would silently drop every deferral and re-emit the failing
/// derivation.
#[test]
fn a_deferral_the_task_does_not_carry_names_its_fids() {
    let g = graph_of(
        "rule mkenums\n  command = glib-mkenums $in > $out\n\
             build gen.h: mkenums src.h\n\
             build other.h: mkenums src.h\n\
             rule cc\n  command = gcc -c $in -o $out\n\
             build a.o: cc a.c\n",
    );
    let gen = g.files.lookup("gen.h").unwrap();
    let other = g.files.lookup("other.h").unwrap();
    let consumer = g.files.by_id[g.files.lookup("a.o").unwrap()].input.unwrap();
    let defer = DeferMiss {
        // Unsorted with a duplicate: the answer is the SET, not the
        // order discovery found the misses.
        fids: vec![other, gen, other],
        header: "gen.h".to_string(),
        at: PathBuf::new(),
    };
    let mut want = vec![gen, other];
    want.sort_by_key(n2::densemap::Index::index);
    assert_eq!(defer.new_ids(&g.builds[consumer]), want);
}

/// THE CYCLE GUARD, on the production predicate: a producer that
/// transitively reaches the consumer through its ordering inputs
/// refuses the deferral. Two UNORDERED edges pass (None); a producer
/// whose inputs reach the consumer fails (Some).
#[test]
fn a_producer_that_reaches_the_consumer_is_a_cycle() {
    let mut g = graph_of(
        "rule cc\n  command = gcc -c $in -o $out\n\
             build a.o: cc a.c\n\
             build b.h: cc b.c\n",
    );
    let consumer = g.files.by_id[g.files.lookup("a.o").unwrap()].input.unwrap();
    let producer = g.files.by_id[g.files.lookup("b.h").unwrap()].input.unwrap();
    // Unordered: no cycle.
    assert!(super::producer_cycle(&g, consumer, &[producer]).is_none());
    // Now order the producer after the consumer: b.h's edge gains the
    // consumer's produced node as an implicit input (through the same
    // graph edit the deferral makes), which the DFS follows back to
    // the consumer.
    let a_fid = g.files.lookup("a.o").unwrap();
    crate::dyndep::add_implicit_input(&mut g, producer, a_fid);
    assert_eq!(
        super::producer_cycle(&g, consumer, &[producer]),
        Some(consumer)
    );
}

/// THE RESOLVER'S OWN ANSWER: `canonicalize_cached` is what the scan
/// walks, so this pins that a file the fixture wrote resolves. A
/// control for the two negatives above: if this failed, their `None`
/// would be evidence about the fixture, not the subject.
#[test]
fn a_fixture_header_the_fixture_wrote_resolves() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-resolves-{}", std::process::id()));
    let build = d.join("build");
    std::fs::create_dir_all(build.join("inc")).unwrap();
    std::fs::write(build.join("inc/real.h"), "#pragma once\n").unwrap();
    std::env::set_current_dir(&build).unwrap();
    let got = c_include_parser::canonicalize_cached(Path::new("inc").join("real.h"), None).is_ok();
    std::env::set_current_dir(prev).unwrap();
    assert!(got, "the fixture header must resolve");
}

/// qtbase's drive: the compiler's own `<memory>` misses every `-I`, and
/// qtbase passes the module tree itself as one (`-I<build>/include/
/// QtWidgets`). `include/QtWidgets/memory` lies inside the tree, and the
/// first rule deferred hundreds of compiles that build today on it. A
/// tree match counts only from an include dir outside the tree; the
/// control in the same index is the real case, from `-I<build>/include`.
#[test]
fn a_system_header_missed_through_a_tree_include_dir_is_not_a_miss() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-memory-{}", std::process::id()));
    let build = d.join("build");
    std::fs::create_dir_all(build.join("include/QtWidgets")).unwrap();
    std::fs::create_dir_all(d.join("src")).unwrap();
    let tu = d.join("src/main.cpp");
    std::fs::write(&tu, "#include <memory>\nint main(){return 0;}\n").unwrap();
    let tu2 = d.join("src/gtk.cpp");
    std::fs::write(&tu2, "#include <QtWidgets/QWidget>\n").unwrap();
    let cmd = format!(
        "c++ -I{b}/include/QtWidgets -I{b}/include -c {} -o main.o",
        tu.display(),
        b = build.display()
    );
    std::env::set_current_dir(&build).unwrap();
    let (idx, rep) = qt_widgets_index();
    let memory = first_miss(&idx, std::slice::from_ref(&tu), &cmd, &build, None, &[]);
    let real = first_miss(&idx, &[tu2], &cmd, &build, None, &[]);
    std::env::set_current_dir(prev).unwrap();
    assert!(
        memory.is_none(),
        "<memory> through a tree dir must not defer"
    );
    assert_eq!(real.expect("QtWidgets/QWidget defers").fids, vec![rep]);
}

/// qtbase's DBus PCH header includes the master header by ABSOLUTE
/// spelling, a file the task holds under its build-dir-relative key in
/// the virtual map. It resolves, so nothing defers; the first resolver
/// asked only the absolute form and deferred a compile that builds.
#[test]
fn an_absolute_spelling_the_virtual_map_holds_relatively_resolves() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-abs-{}", std::process::id()));
    let build = d.join("build");
    std::fs::create_dir_all(build.join("src/dbus")).unwrap();
    let pch = build.join("src/dbus/cmake_pch.hxx");
    std::fs::write(
        &pch,
        format!("#include \"{}/include/QtCore/QtCore\"\n", build.display()),
    )
    .unwrap();
    let held = d.join("held-QtCore");
    std::fs::write(&held, "").unwrap();
    let mut vp = HashMap::default();
    vp.insert(PathBuf::from("include/QtCore/QtCore"), held);
    let g = graph_of(
            "rule syncqt\n  command = syncqt $out\n\
             build src/corelib/Core_syncqt_timestamp include/QtCore/QtCoreVersion include/QtCore/QtCore: syncqt\n",
        );
    let master = g.files.lookup("include/QtCore/QtCore").unwrap();
    let idx = ProducerIndex::new(
        [("include/QtCore/QtCore".to_string(), master)]
            .into_iter()
            .collect(),
        Default::default(),
    );
    let cmd = format!(
        "c++ -I{}/include -c {} -o x.o",
        build.display(),
        pch.display()
    );
    std::env::set_current_dir(&build).unwrap();
    let got = first_miss(&idx, &[pch], &cmd, &build, Some(&vp), &[]);
    std::env::set_current_dir(prev).unwrap();
    assert!(got.is_none(), "a header the task holds must not defer");
}

/// The index of qtbase's real Widgets syncqt edge (build.ninja:19254,
/// relative outputs): `include/QtWidgets` is a tree, its representative
/// one of the files the edge declares, and the timestamp beside it is a
/// plain file. The first index never held this tree.
#[test]
fn the_syncqt_edge_indexes_its_module_tree() {
    let g = graph_of(
        "rule CUSTOM_COMMAND\n  command = $COMMAND\n\
             build src/widgets/Widgets_syncqt_timestamp include/QtWidgets/QtWidgetsVersion \
             include/QtWidgets/qtwidgetsversion.h src/widgets/Widgets.version.private_content \
             include/QtWidgets/QtWidgets: CUSTOM_COMMAND\n  COMMAND = syncqt\n",
    );
    let idx = producer_index_of(&g);
    let rep = idx
        .trees
        .get("include/QtWidgets")
        .copied()
        .expect("the tree is indexed");
    let declared: Vec<_> = [
        "include/QtWidgets/QtWidgetsVersion",
        "include/QtWidgets/qtwidgetsversion.h",
        "include/QtWidgets/QtWidgets",
    ]
    .iter()
    .map(|n| g.files.lookup(n).unwrap())
    .collect();
    assert!(declared.contains(&rep));
    assert!(idx
        .files
        .contains_key("src/widgets/Widgets_syncqt_timestamp"));
    assert!(!idx.trees.contains_key("src/widgets"));
}

/// glslang 16.6.0's intrinsic-header edge (build.ninja, configure kept)
/// declares one file under `include/glslang/` and runs order-only after
/// the library. It does not own the directory: cmake wrote
/// `include/glslang/build_info.h` at configure time, and a compile
/// including it through `-I<build>/include` is not a miss. The control is
/// qtbase's syncqt edge, which still indexes its tree; libcamera's two
/// mojom edges declare no tree either.
#[test]
fn only_the_syncqt_edge_owns_its_include_directory() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-include-owner-{}", std::process::id()));
    let build = d.join("build");
    std::fs::create_dir_all(build.join("include/glslang")).unwrap();
    std::fs::write(build.join("include/glslang/build_info.h"), "#define V 1\n").unwrap();
    std::fs::create_dir_all(d.join("src")).unwrap();
    let tu = d.join("src/ShaderLang.cpp");
    std::fs::write(&tu, "#include \"glslang/build_info.h\"\n").unwrap();
    let g = graph_of(
            "rule CUSTOM_COMMAND\n  command = $COMMAND\n\
             build include/glslang/glsl_intrinsic_header.h: CUSTOM_COMMAND || glslang/libglslang.so\n  \
             COMMAND = python3 gen_extension_headers.py -o include/glslang/glsl_intrinsic_header.h\n\
             build src/corelib/Core_syncqt_timestamp include/QtCore/QtCoreVersion: CUSTOM_COMMAND\n  \
             COMMAND = syncqt\n",
        );
    let idx = producer_index_of(&g);
    assert!(!idx.trees.contains_key("include/glslang"));
    assert!(idx
        .files
        .contains_key("include/glslang/glsl_intrinsic_header.h"));
    assert!(
        idx.trees.contains_key("include/QtCore"),
        "syncqt still owns its tree"
    );
    let cmd = format!(
        "c++ -I{}/include -c {} -o x.o",
        build.display(),
        tu.display()
    );
    std::env::set_current_dir(&build).unwrap();
    let got = first_miss(&idx, &[tu], &cmd, &build, None, &[]);
    std::env::set_current_dir(prev).unwrap();
    assert!(
        got.is_none(),
        "a configure-written header is on disk, not produced"
    );
    use super::common_include_root;
    use std::path::PathBuf as PB;
    assert_eq!(
        common_include_root(&[PB::from("include/glslang/glsl_intrinsic_header.h")]),
        None
    );
    assert_eq!(
        common_include_root(&[PB::from("include/libcamera/ipa/core.mojom-module")]),
        None
    );
}

/// qtbase's Bootstrap compiles, which build today: `<QtCore/
/// qcompilerdetection.h>` through `-I<build>/include`, supplied by the
/// include/QtCore tree the task CARRIES, which the static arm cannot look
/// into. Carried, it resolves and nothing defers; the control is the
/// same task without the tree, which defers on it.
#[test]
fn a_spelling_inside_a_carried_tree_is_not_a_miss() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-carried-tree-{}", std::process::id()));
    let build = d.join("build");
    std::fs::create_dir_all(build.join("include")).unwrap();
    std::fs::create_dir_all(d.join("src")).unwrap();
    let tu = d.join("src/qhash.cpp");
    std::fs::write(&tu, "#include <QtCore/qcompilerdetection.h>\n").unwrap();
    let cmd = format!(
        "c++ -I{}/include -c {} -o qhash.o",
        build.display(),
        tu.display()
    );
    let g = graph_of(
            "rule syncqt\n  command = syncqt $out\n\
             build src/corelib/Core_syncqt_timestamp include/QtCore/QtCoreVersion include/QtCore/QtCore: syncqt\n",
        );
    let idx = super::producer_index_of(&g);
    std::env::set_current_dir(&build).unwrap();
    let carried = first_miss(
        &idx,
        std::slice::from_ref(&tu),
        &cmd,
        &build,
        None,
        &[PathBuf::from("include/QtCore")],
    );
    let bare = first_miss(&idx, &[tu], &cmd, &build, None, &[]);
    std::env::set_current_dir(prev).unwrap();
    assert!(carried.is_none(), "a carried tree supplies the header");
    assert!(bare.is_some(), "without the tree it is the miss");
}

/// THE KEPT TREE'S CASE: a previous or parallel run placed
/// `include/QtWidgets/QWidget` in the build dir, so it is on disk, while
/// the task does not hold it and its sandbox will not have it. That copy
/// must not hide the miss: the index is asked before the disk. The
/// control is the same file HELD (a virtual-map key), which resolves.
#[test]
fn a_produced_header_on_disk_but_not_held_is_still_the_miss() {
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-ondisk-{}", std::process::id()));
    let (tu, cmd) = gtk_fixture(&d);
    let build = d.join("build");
    std::fs::create_dir_all(build.join("include/QtWidgets")).unwrap();
    std::fs::write(build.join("include/QtWidgets/QWidget"), "").unwrap();
    std::env::set_current_dir(&build).unwrap();
    let (idx, rep) = qt_widgets_index();
    let on_disk = first_miss(&idx, std::slice::from_ref(&tu), &cmd, &build, None, &[]);
    let mut vp = HashMap::default();
    vp.insert(
        PathBuf::from("include/QtWidgets/QWidget"),
        build.join("include/QtWidgets/QWidget"),
    );
    let held = first_miss(&idx, &[tu], &cmd, &build, Some(&vp), &[]);
    std::env::set_current_dir(prev).unwrap();
    assert_eq!(
        on_disk.expect("a disk copy is not the task's").fids,
        vec![rep]
    );
    assert!(held.is_none(), "a held header resolves");
}

/// The preprocessor separates a live miss from an `#if` branch the build
/// never takes, which the scanner cannot: qtbase's QtSql compiles deferred
/// on QtGui headers in dead branches. Two runs of the real compiler with
/// live.h absent and then present: it is confirmed both times, the dead
/// spelling never, an unrelated missing header ahead of it does not stop
/// the run, and a same-named header at another place (opencv's source
/// `version.hpp` against the produced one) confirms nothing.
#[test]
fn the_preprocessor_confirms_the_live_miss_and_not_the_dead_branch() {
    if std::process::Command::new("gcc")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("SKIP: no gcc on PATH; this test needs the real preprocessor");
        return;
    }
    let _g = super::CHDIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::env::current_dir().unwrap();
    let d = super::Scratch::new(format!("nn-defer-cpp-{}", std::process::id()));
    std::fs::create_dir_all(d.join("inc")).unwrap();
    // An unrelated header the disk lacks comes FIRST, as qtbase gtk3's
    // `qpa/qplatformthemeplugin.h` does: the run must not stop there.
    std::fs::write(
        d.join("tu.c"),
        "#include <carried/elsewhere.h>\n#if 0\n#include <dead/dead.h>\n#endif\n\
             #include <live/live.h>\nint x;\n",
    )
    .unwrap();
    let here = d.join(".");
    std::env::set_current_dir(&here).unwrap();
    let cmd = "gcc -Iinc -c tu.c -o tu.o";
    let cand = |h: &str, at: &str| DeferMiss {
        fids: vec![],
        header: h.into(),
        at: PathBuf::from(at),
    };
    let cands = || {
        vec![
            cand("dead/dead.h", "inc/dead/dead.h"),
            cand("live/live.h", "inc/live/live.h"),
        ]
    };
    let absent = super::preprocessor_confirmed(cmd, &here, None, cands());
    std::fs::create_dir_all(d.join("inc/live")).unwrap();
    std::fs::write(d.join("inc/live/live.h"), "").unwrap();
    let present = super::preprocessor_confirmed(cmd, &here, None, cands());
    let elsewhere = super::preprocessor_confirmed(
        cmd,
        &here,
        None,
        vec![cand("live/live.h", "gen/live/live.h")],
    );
    std::env::set_current_dir(prev).unwrap();
    let names = |v: Vec<DeferMiss>| v.into_iter().map(|m| m.header).collect::<Vec<_>>();
    assert_eq!(names(absent), vec!["live/live.h".to_string()]);
    assert_eq!(names(present), vec!["live/live.h".to_string()]);
    assert!(
        elsewhere.is_empty(),
        "a same-named file elsewhere is not the produced one"
    );
}

/// A RUN THAT CANNOT COMPLETE KEEPS ITS CANDIDATES. The run fails because
/// the produced header is absent, so discarding every candidate here made
/// the deferral unsatisfiable for exactly the edges it exists to serve
/// (qtwebengine's `net/disk_cache/buildflags.h`: detected miss, `-M -MG`
/// exit 1, no depfile, no deferral, sandbox compile died on the header).
/// The negative control sits in the SAME test: a run that SUCCEEDS and
/// lists no candidate must still drop them, so the assertion below is
/// about the failure arm and not about the filter being gone.
#[test]
fn a_failed_preprocessor_run_keeps_its_candidates() {
    let cand = |h: &str| {
        vec![DeferMiss {
            fids: vec![],
            header: h.into(),
            at: PathBuf::from(format!("include/{h}")),
        }]
    };
    // The failure arm: no compiler at all, so the run cannot answer.
    let got = super::preprocessor_confirmed(
        "/nonexistent/cc -c x.c -o x.o",
        Path::new("/"),
        None,
        cand("QtWidgets/QWidget"),
    );
    assert_eq!(
        got.iter().map(|c| c.header.as_str()).collect::<Vec<_>>(),
        vec!["QtWidgets/QWidget"],
        "a failed run has not answered which candidates are live"
    );
    // THE CONTROL, where the fixture can execute: a real preprocessor
    // that succeeds and never names the candidate still filters it out.
    if std::process::Command::new("gcc")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("SKIP control: no gcc on PATH");
        return;
    }
    let d = super::Scratch::new(format!("nn-defer-failctl-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("tu.c"), "int x;\n").unwrap();
    let cmd = format!("gcc -c {}/tu.c -o tu.o", d.display());
    let dropped = super::preprocessor_confirmed(&cmd, &d, None, cand("dead/branch.h"));
    assert!(
        dropped.is_empty(),
        "a run that succeeds without naming the candidate must drop it: {:?}",
        dropped
            .iter()
            .map(|c| c.header.as_str())
            .collect::<Vec<_>>()
    );
}

/// Only module trees hold a spelling; an autogen tree, qtbase gtk3's
/// first include dir, does not.
#[test]
fn only_module_trees_are_carried() {
    let df = |p: &str| {
        super::DerivedFile::new(
            super::SingleDerivedPath::Opaque("00000000000000000000000000000000-x".parse().unwrap()),
            PathBuf::from(p),
            None,
        )
    };
    let got = super::carried_module_trees(&[
        df("include/QtGui"),
        df("src/plugins/platformthemes/gtk3/QGtk3ThemePlugin_autogen"),
        df("include/QtCore/.nn-tree"),
        df("src/gui/qguiapplication.cpp"),
    ]);
    assert_eq!(
        got,
        vec![
            PathBuf::from("include/QtGui"),
            PathBuf::from("include/QtCore")
        ]
    );
}

/// THE TASK'S VIEW, NOT THE DISK: qtbase's `mocs_compilation.cpp` and
/// libsecret's valac output are generated translation units the build
/// dir does not hold, and the confirming run died on them. Here the
/// build dir is empty on disk and the view (a sibling, as `task_view`
/// makes it) holds the generated unit and a carried header; with the
/// view the live miss is confirmed, without it nothing is.
#[test]
fn the_preprocessor_runs_in_the_task_view() {
    if std::process::Command::new("gcc")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("SKIP: no gcc on PATH; this test needs the real preprocessor");
        return;
    }
    let d = super::Scratch::new(format!("nn-defer-view-{}", std::process::id()));
    let build = d.join("build");
    let view = d.join(".view");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::create_dir_all(view.join("gen")).unwrap();
    std::fs::create_dir_all(view.join("inc/carried")).unwrap();
    std::fs::write(view.join("inc/carried/config.h"), "#define FEATURE 1\n").unwrap();
    std::fs::write(
        view.join("gen/tu.c"),
        "#include <carried/config.h>\n#if FEATURE\n#include <live/live.h>\n#endif\n",
    )
    .unwrap();
    let cmd = format!("gcc -I{b}/inc -c {b}/gen/tu.c -o tu.o", b = build.display());
    let cand = || {
        vec![DeferMiss {
            fids: vec![],
            header: "live/live.h".into(),
            at: PathBuf::from("inc/live/live.h"),
        }]
    };
    let with_view = super::preprocessor_confirmed(&cmd, &build, Some(&view), cand());
    let without = super::preprocessor_confirmed(&cmd, &build, None, cand());
    assert_eq!(with_view.len(), 1, "the view holds the unit and the config");
    // THE VIEW IS WHAT DECIDES, not the failure arm: the bare disk has no
    // translation unit, so the run cannot complete and the candidate
    // survives on the index's proof. The control that the run STILL
    // filters is `a_failed_preprocessor_run_keeps_its_candidates`, whose
    // fixture gives the preprocessor a unit it can actually read.
    assert_eq!(
        without.len(),
        1,
        "a run that cannot complete keeps the candidate on the index's proof"
    );
}

/// CMake writes a phony edge over every file the configure step read;
/// opencv's source `opencv2/core/version.hpp` is one, and indexing it as
/// produced deferred 210 compiles. A phony output is not produced; the
/// control is a real edge's output in the same graph.
#[test]
fn a_phony_output_is_not_indexed() {
    let g = graph_of(
        "rule gen\n  command = gen $out\n\
             build gen/config.h: gen\n\
             build /src/modules/core/include/opencv2/core/version.hpp: phony\n",
    );
    let idx = producer_index_of(&g);
    assert!(idx.files.contains_key("gen/config.h"));
    assert!(!idx
        .files
        .keys()
        .any(|k| k.ends_with("opencv2/core/version.hpp")));
}

/// A tree in the view is real directories with a link per file, as the
/// task's `link_tree` makes it: qtbase's `moc_*.cpp` climbs out of its
/// autogen tree with `../..`, and through one link to the store directory
/// the kernel resolved `..` inside the store and reached nothing.
#[test]
fn a_climb_out_of_a_tree_in_the_view_lands_in_the_view() {
    let d = super::Scratch::new(format!("nn-defer-viewtree-{}", std::process::id()));
    let store = d.join("store");
    let tree = store.join("0000000000000000000000000000000a-tree");
    std::fs::create_dir_all(tree.join("sub")).unwrap();
    std::fs::write(tree.join("sub/moc_x.cpp"), "").unwrap();
    let sib = store.join("0000000000000000000000000000000b-sibling.h");
    std::fs::write(&sib, "").unwrap();
    let build = d.join("build");
    std::fs::create_dir_all(&build).unwrap();
    let sd = super::StoreDir::new(&store).unwrap();
    let input = |name: &str, bp: &str| {
        super::DerivedFile::new(
            super::SingleDerivedPath::Opaque(name.parse().unwrap()),
            PathBuf::from(bp),
            None,
        )
    };
    let view = super::build_view(
        &sd,
        &build,
        &[
            input("0000000000000000000000000000000a-tree", "t"),
            input("0000000000000000000000000000000b-sibling.h", "sibling.h"),
        ],
        &HashMap::default(),
    )
    .expect("a view");
    let climbed = view.join("t/sub/../../sibling.h").exists();
    let _ = std::fs::remove_dir_all(&view);
    assert!(
        climbed,
        "a `..` out of a tree must land beside it in the view"
    );
}

/// A producer that already waits for the consumer is parted from the one
/// that does not, so one bad candidate costs neither the good one nor the
/// run. The self-producer is the shortest cycle.
#[test]
fn a_cyclic_producer_is_parted_from_the_rest() {
    let g = graph_of(
        "rule cc\n  command = gcc -c $in -o $out\n\
             build a.o: cc a.c\n\
             build after.h: cc a.o\n\
             build free.h: cc b.c\n",
    );
    let fid = |n: &str| g.files.lookup(n).unwrap();
    let consumer = g.files.by_id[fid("a.o")].input.unwrap();
    let (keep, cyclic) = super::split_cyclic(
        &g,
        consumer,
        &[fid("after.h"), fid("free.h"), fid("a.o"), fid("b.c")],
    );
    assert_eq!(keep, vec![fid("free.h"), fid("b.c")]);
    assert_eq!(cyclic, vec![fid("after.h"), fid("a.o")]);
}

/// DRV mode confirms against its own tree, where a header another edge
/// writes is absent. `HAVE_NET` comes from one such header, so the run that
/// cannot open it reads `net.h` as dead and must not be believed. With every
/// listed file on disk the same run rules the dead branch out.
#[test]
fn a_tree_that_lacks_a_header_rules_nothing_out() {
    if std::process::Command::new("gcc")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("SKIP: no gcc on PATH");
        return;
    }
    let d = super::Scratch::new(format!("nn-defer-tree-{}", std::process::id()));
    std::fs::create_dir_all(d.join("gen")).unwrap();
    std::fs::write(
        d.join("tu.c"),
        "#include \"config.h\"\n#ifdef HAVE_NET\n#include \"net.h\"\n#endif\nint x;\n",
    )
    .unwrap();
    let cmd = format!("gcc -I{0}/gen -c {0}/tu.c -o tu.o", d.display());
    let ask = || {
        let cand = DeferMiss {
            fids: vec![],
            header: "net.h".into(),
            at: PathBuf::from("gen/net.h"),
        };
        super::confirmed_on_the_tree(&cmd, &d, vec![cand]).len()
    };
    assert_eq!(ask(), 1, "config.h is absent, so the run proves nothing");
    std::fs::write(d.join("gen/config.h"), "").unwrap();
    assert_eq!(ask(), 0, "the whole tree is there and the branch is dead");
    std::fs::write(d.join("gen/config.h"), "#define HAVE_NET\n").unwrap();
    assert_eq!(ask(), 1, "net.h is live and nobody has written it");
}

/// The questions of a compile are those its files ask, in order, each once: a
/// spelling asked quoted and angled, or as `#include_next`, is another one, and
/// `./gen.h` is not. Kept answers are the first ones.
#[test]
fn each_question_is_asked_of_the_first_file_that_asks_it() {
    let dir = crate::task::Scratch::new(format!("nn-questions-{}", std::process::id()));
    let scan = |name: &str, text: &str| {
        let at = dir.join(name);
        std::fs::write(&at, text).unwrap();
        c_include_parser::scan_directives(&at).unwrap()
    };
    let a = scan(
        "a.h",
        "#include \"none.h\"\n#include \"gen.h\"\n#include <gen.h>\n",
    );
    let b = scan(
        "b.h",
        "#include \"./gen.h\"\n#include_next <gen.h>\n#include <sub/gen.h>\n",
    );
    let files = [("gen.h".to_string(), n2::graph::FileId::from(0))];
    let idx = ProducerIndex::new(files.into_iter().collect(), Default::default());
    let forward = [(0, 1), (0, 2), (1, 1), (1, 2)];
    let back = [(0, 0), (0, 1), (0, 2), (1, 2)];
    for _ in 0..2 {
        assert_eq!(idx.may_hits_of(&[&a, &b]), forward);
        assert_eq!(idx.may_hits_of(&[&b, &a]), back);
    }
}

/// A header the walk listed and could not read stands between two it read, and
/// each of those still gets its own text. Told apart by place: a second path
/// spelled like one that was read has nothing.
#[test]
fn an_unread_include_leaves_the_others_their_scans() {
    let paths: Vec<PathBuf> = ["a.c", "made.h", "b.h", "a.c"].map(PathBuf::from).into();
    let includes: Vec<std::borrow::Cow<Path>> = paths.iter().map(|p| p.as_path().into()).collect();
    let scans = [(&*paths[0], 'a'), (&*paths[2], 'b')];
    let read: Vec<_> = super::with_what_was_read(&includes, &scans).collect();
    let expected = [Some(&'a'), None, Some(&'b'), None];
    assert_eq!(
        read.iter().map(|(_, scan)| *scan).collect::<Vec<_>>(),
        expected
    );
    assert!(read.iter().map(|(p, _)| *p).eq(&paths));
}
