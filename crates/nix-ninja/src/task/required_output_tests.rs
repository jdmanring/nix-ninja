use super::{command_read_files, required_outputs_of};
use std::path::PathBuf;

const RULES: &str = "rule cc\n  command = cc -c $in -o $out\n\
                         rule custom\n  command = gen.sh\n";

/// The names of the files some command reads in `edges`.
fn read_names(edges: &str) -> Vec<String> {
    let mut loader = n2::load::Loader::new();
    let mut bytes = format!("{RULES}{edges}").into_bytes();
    bytes.push(0);
    loader.parse(PathBuf::from("build.ninja"), &bytes).unwrap();
    let mut names: Vec<String> = command_read_files(&loader.graph)
        .into_iter()
        .map(|fid| loader.graph.files.by_id[fid].name.clone())
        .collect();
    names.sort();
    names
}

#[test]
fn a_consumed_byproduct_is_read_and_an_ordering_marker_is_not() {
    // hipify's shape: one custom target writes a source, a header and
    // its stamp; the compile reads the source and orders after the
    // target. `all` asks for everything and is no command's input.
    let read = read_names(
        "build CMakeFiles/hipify units/scale.hip units/scale.h: custom ../src/scale.cu\n\
             build hipify: phony CMakeFiles/hipify units/scale.hip units/scale.h\n\
             build scale.o: cc units/scale.hip || hipify\n\
             build CMakeFiles/doc out/doc.html: custom\n\
             build doc: phony CMakeFiles/doc\n\
             build all: phony scale.o doc\n",
    );
    assert_eq!(read, ["../src/scale.cu", "units/scale.hip"]);
}

/// doxygen's shape: a directory's install step names the directory's
/// `all`, which aliases a custom target's stamp and byproducts.
#[test]
fn a_phony_a_command_names_is_not_a_read_of_its_members() {
    let read = read_names(
        "build CMakeFiles/check_git gitversion.cpp git_state: custom\n\
             build check_git: phony CMakeFiles/check_git gitversion.cpp git_state\n\
             build all: phony check_git\n\
             build gitversion.o: cc gitversion.cpp || check_git\n\
             build CMakeFiles/install.util: custom all\n",
    );
    assert_eq!(read, ["all", "gitversion.cpp"]);
}

#[test]
fn only_a_custom_targets_read_byproducts_are_required() {
    let p = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
    let hipify = p(&["CMakeFiles/hipify", "units/scale.hip", "units/scale.h"]);
    assert_eq!(
        required_outputs_of(&hipify, &p(&["units/scale.hip"])),
        ["units/scale.hip"]
    );
    assert!(required_outputs_of(&hipify, &[]).is_empty());
    // The stamp is a marker even where a command names it.
    assert_eq!(
        required_outputs_of(
            &p(&["CMakeFiles/gen", "g.h"]),
            &p(&["CMakeFiles/gen", "g.h"])
        ),
        ["g.h"]
    );
    // No stamp, no tolerance to narrow: an add_custom_command output is
    // already required by the task, and its derivation stays as it was.
    assert!(required_outputs_of(&p(&["gen/a.c", "gen/a.h"]), &p(&["gen/a.c"])).is_empty());
}
