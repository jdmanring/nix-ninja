//! A `-Wl` GROUP MEMBER THAT ANOTHER EDGE WRITES.
//!
//! compiler-rt names its sanitizer version script inside
//! `-Wl,--version-script,<path>`, an `add_custom_command(OUTPUT)` writes
//! it, and nothing declares it to the link.
//!
//! THESE ASSERTIONS DO NOT REACH THE FIX. The defect was an existence
//! test sitting one guard ABOVE this resolution in `new_task`, so a
//! script no edge had written yet was dropped before the resolution could
//! run; hoisting that test back leaves every assertion here passing. The
//! ordering is witnessed by `version-script-generated-repro.sh` arm 2
//! (A, FAILS at `2bc9b1e`, BUILDS at `21767b0`) and by
//! `version-script-generated-b.sh` under the exact mirror. What is
//! covered here is the two guards INSIDE the predicate, both cheap to
//! break and one of them invisible on configuration A, which relativizes
//! the candidate before the reader ever sees it.
use super::*;
use harmonia_store_path::StorePath;
use n2::graph::{BuildId, FileId, GraphFiles};

const BUILD_DIR: &str = "/build/source/build";
const VERS: &str = "lib/nsan/clang_rt.nsan-dynamic-x86_64.vers";
const SRC: &str = "src/checked-in.vers";

fn out(name: &str) -> DerivedFile {
    DerivedFile {
        derived_path: SingleDerivedPath::Opaque(
            StorePath::from_bytes(b"00000000000000000000000000000000-vers")
                .expect("fixture store path"),
        ),
        build_path: PathBuf::from(name),
        rel_path: None,
    }
}

/// The version script as a PRODUCED node and a checked-in script as a
/// SOURCE, each with an output the scheduler has already resolved.
fn fixture() -> (GraphFiles, HashMap<FileId, DerivedFile>) {
    let mut files = GraphFiles::default();
    let produced = files.id_from_canonical(VERS.to_string());
    files.by_id[produced].input = Some(BuildId::from(0usize));
    let source = files.id_from_canonical(SRC.to_string());
    let derived = HashMap::from_iter([(produced, out(VERS)), (source, out(SRC))]);
    (files, derived)
}

fn ask(cand: &str) -> Option<PathBuf> {
    let (files, derived) = fixture();
    wl_produced_output(Path::new(BUILD_DIR), &files, &derived, cand).map(|d| d.build_path)
}

#[test]
fn a_relative_candidate_resolves_to_the_producing_edges_output() {
    assert_eq!(ask(VERS), Some(PathBuf::from(VERS)));
}

#[test]
fn an_absolute_candidate_is_relativised_before_the_lookup() {
    // cmake emits the flag absolute while graph names are ninja
    // spellings, so without the strip_prefix the lookup misses and the
    // reader falls through to bytes that do not exist yet.
    assert_eq!(
        ask(&format!("{BUILD_DIR}/{VERS}")),
        Some(PathBuf::from(VERS))
    );
}

#[test]
fn a_source_file_the_graph_holds_is_not_a_produced_node() {
    // The bytes are the right answer for a checked-in script. Preferring
    // the graph entry is the same file by a longer route today and a
    // dangling reference the moment it is not.
    assert_eq!(ask(SRC), None);
}

#[test]
fn a_candidate_outside_the_build_directory_has_no_graph_node() {
    assert_eq!(ask("/nix/store/aaaa-x.vers"), None);
}

#[test]
fn a_produced_node_whose_edge_has_not_run_resolves_to_nothing() {
    // ZERO CASE WITH ITS CONTROL: `derived_files` holds only edges the
    // scheduler ran, so a lookup can find the node and still have no
    // output. Falling through to the bytes is the only available answer;
    // carrying a hole is not.
    let (files, _) = fixture();
    let empty: HashMap<FileId, DerivedFile> = HashMap::default();
    assert!(wl_produced_output(Path::new(BUILD_DIR), &files, &empty, VERS).is_none());
    // The control: the same graph WITH the output resolves.
    let (files, derived) = fixture();
    assert!(wl_produced_output(Path::new(BUILD_DIR), &files, &derived, VERS).is_some());
}
