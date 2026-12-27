use super::*;

/// The runtime-lib shape table: relative .so and .so.N and meson
/// .symbols pull in; store-path libs, objects, and sources stay out.
/// The orc failure row is `liborc-0.4.so.0.42.0` reached through
/// `liborc-0.4.so.0.42.0.symbols`.
#[test]
fn absolute_cmdline_args_rebase_into_the_build_tree() {
    use super::absolute_file_candidate as cand;
    use crate::relative_from::relative_from;
    use std::path::{Path, PathBuf};
    // svt-av1's two spellings.
    assert_eq!(
        cand("/build/source/Source/Lib/Codec/ConfigureGitVersion.cmake"),
        Some("/build/source/Source/Lib/Codec/ConfigureGitVersion.cmake")
    );
    assert_eq!(
        cand("INPUT_FILE=/build/source/Source/Lib/Codec/EbVersion.h.in"),
        Some("/build/source/Source/Lib/Codec/EbVersion.h.in")
    );
    // Not candidates: relative, flag-shaped, VAR=relative.
    assert_eq!(cand("../Source/x.c"), None);
    assert_eq!(cand("OUTPUT_FILE=EbVersion.h"), None);
    let base = Path::new("/build/source/build");
    assert_eq!(
        relative_from(Path::new("/build/source/Source/a.cmake"), base),
        Some(PathBuf::from("../Source/a.cmake"))
    );
    // Sharing only the root is outside the project tree.
    assert!(!super::same_project_tree(base, Path::new("/etc/passwd")));
    assert!(super::same_project_tree(base, Path::new("/build/source/x")));
    // Judged where a climb lands, not by its first spelled component.
    assert!(!super::same_project_tree(
        base,
        Path::new("/build/source/../../etc/passwd")
    ));
    assert!(super::same_project_tree(
        base,
        Path::new("/build/x/../source/y")
    ));
}

/// C-ARES' GEOMETRY, AND THE REASON THE CALLER NEEDED ITS OWN PREDICATE.
///
/// The scanner reads the BODIES of string macros, so a header declaring a
/// host file declares it as an include. `ares_private.h` carries
/// `PATH_HOSTS "/etc/hosts"` and `PATH_RESOLV_CONF "/etc/resolv.conf"`,
/// and both arrived as ABSOLUTE includes. Declared, they were spelled
/// from the build dir as `../../../etc/hosts` - a climb past the root -
/// so the task's deepening guard read that as a cwd error, moved the
/// working directory to `build/nnd0`, and every one of the package's
/// thirty-five real inputs then resolved a name too deep. The whole
/// source tree and all three `-I` directories vanished together.
///
/// THIS EXERCISES THE FUNCTION THE CALLER CALLS, not the rule beneath it.
/// An earlier shape of this test asserted `same_project_tree` and the
/// climb arithmetic, both of which are true whether or not the caller
/// asks - a control whose arms cannot differ, which is the defect this
/// whole class keeps producing. Mutating the caller's guard away must
/// fail HERE.
#[test]
fn a_host_path_include_is_not_carried_and_cannot_outrun_the_build_dir() {
    let build_dir = Path::new("/build/c-ares-1.34.8/build");
    let carry = |s: &str| super::host_path_not_this_trees_to_carry(build_dir, Path::new(s));

    // NOT CARRIED: the two the package actually produces, plus a third
    // shape, all absolute and outside the tree.
    for host in ["/etc/hosts", "/etc/resolv.conf", "/dev/null"] {
        assert!(carry(host), "{host} must not be this tree's to carry");
    }

    // CARRIED: the package's own sources and headers, absolute or not.
    // An absolute path INSIDE the tree stays, and a relative one is the
    // caller's business rather than this predicate's - it returned
    // `false` here, so the caller keeps it.
    for own in [
        "/build/c-ares-1.34.8/src/lib/util/ares_threads.c",
        "/build/c-ares-1.34.8/include/ares.h",
        "../../c-ares-1.34.8/src/lib/util/ares_threads.c",
        "ares_config.h",
    ] {
        assert!(
            !carry(own),
            "{own} belongs to this tree and must be carried"
        );
    }

    // AND THE CLIMB THE OMISSION PRODUCED, which is why carrying a host
    // path costs the tree: spelling `/etc/hosts` from a two-deep build
    // dir needs three `..`, one more than the dir is deep, so the input
    // is exactly the one the task's deepening guard fires on.
    let below_build = build_dir
        .strip_prefix("/build")
        .map(|r| r.components().count())
        .unwrap_or(usize::MAX);
    assert_eq!(below_build, 2, "the real build dir is two below /build");
    let climb = |s: &str| {
        Path::new(s)
            .components()
            .take_while(|c| matches!(c, std::path::Component::ParentDir))
            .count()
    };
    assert_eq!(climb("../../../etc/hosts"), 3);
    assert!(climb("../../../etc/hosts") > below_build);
    // The package's own sources climb only to the build dir's own depth.
    assert!(climb("../../c-ares-1.34.8/src/lib/util/ares_threads.c") <= below_build);
}

#[test]
fn a_generated_header_under_include_is_not_a_tree() {
    // libvmaf's meson vcs_tag output: a FILE, not a module tree - the
    // old predicate classified it as one, keyed it under /.nn-tree,
    // and every consumer missed it in derived_files (ninth class).
    assert!(!is_tree_path(Path::new("include/vcs_version.h")));
    // The shapes the predicate exists for still match.
    assert!(is_tree_path(Path::new("include/QtSvg")));
    assert!(is_tree_path(Path::new("include/QtSvg/.nn-tree")));
    assert!(is_tree_path(Path::new("foo/bar_autogen")));
    assert!(is_tree_path(Path::new("foo/bar_autogen.dir")));
    for no in [
        "include",
        "include/",
        "includes/QtSvg",
        "include/a/b",
        "./include/a",
        "a/b",
    ] {
        assert!(!is_tree_path(Path::new(no)), "{no}");
    }
}

#[test]
fn depfile_only_declared_when_the_command_writes_it() {
    use super::command_writes_depfile as w;
    // CMake LTO probe: depfile declared, command writes none.
    assert!(!w(
        Some("g++ -g -flto=auto -fPIC -o foo.o -c foo.cpp"),
        None
    ));
    // Ordinary CMake/meson compile lines.
    assert!(w(Some("gcc -MD -MT a.o -MF a.o.d -o a.o -c a.c"), None));
    assert!(w(Some("gcc -MMD -o a.o -c a.c"), None));
    // `-MF` WITHOUT A GENERATION FLAG WRITES NOTHING, and this line
    // used to assert the opposite. gcc does not merely skip the depfile,
    // it refuses the compile outright:
    //     cc1: error: to generate dependencies you must specify
    //                 either '-M' or '-MM'
    // (measured 2026-08-30). nasm is the case that reached a build: it
    // accepts `-MQ`/`-MF` with no generation flag, exits 0, and writes
    // nothing - so declaring the depfile an output failed the task on an
    // output the command never produces. libvmaf, whose meson nasm rule
    // is exactly that shape.
    assert!(!w(Some("gcc -MFa.o.d -o a.o -c a.c"), None));
    assert!(!w(
        Some("nasm -f elf64 -MQ x.obj -MF x.obj.ndep x.asm -o x.obj"),
        None
    ));
    // Flags riding an rspfile count as the command.
    assert!(w(Some("gcc @rsp"), Some("-MD -MF a.o.d -c a.c")));
    // The linker spelling: CMake 3.27+ link edges.
    assert!(w(
        Some("gcc -shared -Wl,--dependency-file=CMakeFiles/x.dir/link.d -o libx.so a.o"),
        None
    ));
    // A path merely CONTAINING the letters is not a flag.
    assert!(!w(Some("gcc -I/opt/x-MD/include -o a.o -c a.c"), None));
    assert!(!w(None, None));
}

#[test]
fn lib_shape_table() {
    assert!(lib_shaped("orc/liborc-0.4.so.0.42.0"));
    assert!(lib_shaped("orc/liborc-0.4.so"));
    assert!(lib_shaped(
        "orc/liborc-0.4.so.0.42.0.p/liborc-0.4.so.0.42.0.symbols"
    ));
    assert!(!lib_shaped(
        "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-glibc/lib/libm.so"
    ));
    assert!(!lib_shaped("orc/liborc-0.4.so.0.42.0.p/orc.c.o"));
    assert!(!lib_shaped("../orc/orc.c"));
    assert!(!lib_shaped("tools/orcc"));
}
use crate::derived::DerivedFile;
use harmonia_store_path::StorePath;

fn df(name: &str) -> DerivedFile {
    DerivedFile::new(
        SingleDerivedPath::Opaque(
            // from_bytes takes the BASENAME, not an absolute path. The
            // hash is 32 characters of nix-base32, whose alphabet omits
            // e/o/u/t but includes 0, so all-zeroes is a valid fixture.
            StorePath::from_bytes(format!("00000000000000000000000000000000-{name}").as_bytes())
                .expect("fixture store path"),
        ),
        PathBuf::from(name),
        None,
    )
}

#[test]
fn concrete_target_resolves_to_itself() {
    let mut outs = HashMap::default();
    outs.insert(FileId::from(1), df("a.o"));
    let got = resolve_target_in(
        &outs,
        &HashMap::default(),
        &HashMap::default(),
        FileId::from(1),
    );
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].build_path, PathBuf::from("a.o"));
}

// The gap this whole change closes. A phony records no derived file of its
// own in this fork - it is expanded at input assembly - so before
// resolve_target existed, naming one as a CLI target reported a missing
// derived file for a build that had in fact succeeded.
#[test]
fn phony_target_resolves_to_the_files_it_aliases() {
    let mut outs = HashMap::default();
    outs.insert(FileId::from(1), df("a.o"));
    outs.insert(FileId::from(2), df("b.o"));
    let mut phony = HashMap::default();
    phony.insert(FileId::from(9), vec![FileId::from(1), FileId::from(2)]);

    let mut got = resolve_target_in(&outs, &phony, &HashMap::default(), FileId::from(9));
    got.sort();
    assert_eq!(
        got.iter().map(|d| d.build_path.clone()).collect::<Vec<_>>(),
        vec![PathBuf::from("a.o"), PathBuf::from("b.o")]
    );
}

#[test]
fn phony_of_phony_resolves_transitively() {
    let mut outs = HashMap::default();
    outs.insert(FileId::from(1), df("a.o"));
    let mut phony = HashMap::default();
    phony.insert(FileId::from(8), vec![FileId::from(1)]);
    phony.insert(FileId::from(9), vec![FileId::from(8)]);

    let got = resolve_target_in(&outs, &phony, &HashMap::default(), FileId::from(9));
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].build_path, PathBuf::from("a.o"));
}

// An ExternalProject named after the prefix it installs into: node 9 is both
// the target and the installed tree, and asking for it gives both.
#[test]
fn a_target_that_is_also_a_tree_resolves_to_both() {
    let mut outs = HashMap::default();
    outs.insert(FileId::from(1), df("tool-install"));
    outs.insert(FileId::from(9), df("tool"));
    let mut phony = HashMap::default();
    phony.insert(FileId::from(9), vec![FileId::from(1)]);
    let got = resolve_target_in(&outs, &phony, &HashMap::default(), FileId::from(9));
    assert_eq!(
        got.iter().map(|d| d.build_path.clone()).collect::<Vec<_>>(),
        vec![PathBuf::from("tool"), PathBuf::from("tool-install")]
    );
}

// ninja lets a build file declare an alias cycle, so this is reachable
// input rather than a defensive flourish. Without the seen-set it hangs,
// and a hang is the one failure mode that writes no error to read.
#[test]
fn alias_cycle_terminates() {
    let mut phony = HashMap::default();
    phony.insert(FileId::from(1), vec![FileId::from(2)]);
    phony.insert(FileId::from(2), vec![FileId::from(1)]);
    let got = resolve_target_in(
        &HashMap::default(),
        &phony,
        &HashMap::default(),
        FileId::from(1),
    );
    assert!(got.is_empty());
}

// openfec's shape, which is the reason the co-output map is consulted
// here at all. The link edge declares three names; `all` reaches only
// the versioned file, and the two aliases were built into their own
// store objects and never placed. `install` then failed one phase
// later on a file the build had produced.
#[test]
fn a_target_pulls_the_other_outputs_of_its_own_edge() {
    // The store NAME is normalized (`normalize_output`); the build_path
    // keeps the climb, which is what the placement joins onto the build
    // directory.
    let named = |store: &str, build: &str| {
        let mut named = df(store);
        named.build_path = PathBuf::from(build);
        named
    };
    let mut outs = HashMap::default();
    outs.insert(
        FileId::from(1),
        named("libopenfec.so.1.4.2", "../bin/Release/libopenfec.so.1.4.2"),
    );
    outs.insert(
        FileId::from(2),
        named("libopenfec.so.1", "../bin/Release/libopenfec.so.1"),
    );
    outs.insert(
        FileId::from(3),
        named("libopenfec.so", "../bin/Release/libopenfec.so"),
    );
    let mut co = HashMap::default();
    let edge = Arc::new(vec![FileId::from(1), FileId::from(2), FileId::from(3)]);
    for f in edge.iter() {
        co.insert(*f, edge.clone());
    }
    let mut phony = HashMap::default();
    phony.insert(FileId::from(9), vec![FileId::from(1)]);

    let mut got = resolve_target_in(&outs, &phony, &co, FileId::from(9));
    got.sort();
    assert_eq!(
        got.iter().map(|d| d.build_path.clone()).collect::<Vec<_>>(),
        vec![
            PathBuf::from("../bin/Release/libopenfec.so"),
            PathBuf::from("../bin/Release/libopenfec.so.1"),
            PathBuf::from("../bin/Release/libopenfec.so.1.4.2"),
        ],
        "naming one output of an edge must place every output of that edge"
    );
}

// The requested file stays FIRST. build.rs's dyndep path reads
// `derived[0]` as the file it asked for, so an expansion that reordered
// the vec would hand it a sibling's bytes to parse.
#[test]
fn the_requested_output_comes_first() {
    let mut outs = HashMap::default();
    outs.insert(FileId::from(1), df("a.dd"));
    outs.insert(FileId::from(2), df("b.stamp"));
    let mut co = HashMap::default();
    let edge = Arc::new(vec![FileId::from(1), FileId::from(2)]);
    for f in edge.iter() {
        co.insert(*f, edge.clone());
    }
    let got = resolve_target_in(&outs, &HashMap::default(), &co, FileId::from(1));
    assert_eq!(got[0].build_path, PathBuf::from("a.dd"));
    assert_eq!(got.len(), 2);
}

// An unknown target must resolve EMPTY rather than to something
// plausible: build() turns the empty vec into the "missing derived file"
// error that names the target, and a silent empty success there would
// report a build that never happened.
#[test]
fn unknown_target_resolves_empty() {
    let got = resolve_target_in(
        &HashMap::default(),
        &HashMap::default(),
        &HashMap::default(),
        FileId::from(7),
    );
    assert!(got.is_empty());
}

// A step's outputs share one list, and following it from each of them made
// preparing qemu's steps quadratic. One that gained a file the others lack (a
// tree that rides a single output) has its own, and is followed all the same.
#[test]
fn a_list_of_outputs_is_followed_once_in_a_walk() {
    let ids = |v: &[usize]| v.iter().map(|&i| FileId::from(i)).collect::<Vec<_>>();
    let mut co = CoOutputs::default();
    add_step_outputs(&mut co, &ids(&[1, 2, 3]));
    add_co_outputs(&mut co, &ids(&[2]), &ids(&[1]));
    add_co_outputs(&mut co, &ids(&[3]), &ids(&[4]));
    let mut followed = Default::default();
    let mut next = |i: usize| siblings_to_follow(&co, &mut followed, FileId::from(i)).to_vec();
    assert_eq!(next(2), ids(&[1, 2, 3]));
    assert_eq!(next(1), ids(&[]), "the same list again");
    assert_eq!(next(3), ids(&[1, 2, 3, 4]), "a longer one");
    assert_eq!(next(5), ids(&[]), "no other outputs");
}

// Outputs that gain a file together keep one list. qemu's generator steps have
// hundreds of outputs and one more that a no-op step declares: with a list for
// each, every compile followed all of them.
#[test]
fn outputs_that_gain_a_file_together_still_share_one_list() {
    let ids = |v: &[usize]| v.iter().map(|&i| FileId::from(i)).collect::<Vec<_>>();
    let mut co = CoOutputs::default();
    // Known before the step starts: 2 has a project reference.
    add_co_outputs(&mut co, &ids(&[2]), &ids(&[9]));
    add_step_outputs(&mut co, &ids(&[1, 2, 3, 4]));
    assert_eq!(*co[&FileId::from(2)], ids(&[2, 9, 1, 3, 4]));
    add_co_outputs(&mut co, &ids(&[1, 2, 3]), &ids(&[7, 3, 8]));
    let list = |i: usize| co[&FileId::from(i)].clone();
    assert_eq!(*list(1), ids(&[1, 2, 3, 4, 7, 8]));
    assert!(Arc::ptr_eq(&list(1), &list(3)));
    assert_eq!(*list(4), ids(&[1, 2, 3, 4]), "it gained nothing");
    assert_eq!(*list(2), ids(&[2, 9, 1, 3, 4, 7, 8]));
}
