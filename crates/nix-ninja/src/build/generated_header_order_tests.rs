use super::*;

const GRAPH: &str = "\
rule cc
  command = g++ $dirs -c $in -o $out
  deps = gcc
  depfile = $out.d
rule gen
  command = gen $in $out
build gen/version.h: gen
build config.hpp: gen
build gen/unwanted.h: gen
build gen/data.txt: gen
build src/beside.h: gen
build src/made.cc: gen
build after.h: gen made.o
build made.o: cc src/made.cc
  dirs = -I.
build tied.o: cc src/made.cc || gen/version.h
  dirs = -Igen
build ties: phony gen/version.h
build phony_tied.o: cc src/made.cc || ties
  dirs = -Igen
build src/late.cc: gen gen/version.h
build late.o: cc src/late.cc
  dirs = -Igen
build absolute.o: cc src/made.cc
  dirs = -isystem /abs/build/gen
build root.o: cc src/made.cc
  dirs = -I/abs/build
build lone.o: cc src/made.cc
build written.o: cc ../written.cc
  dirs = -I.
build linked.so: gen src/made.cc
  dirs = -I.
build app: phony made.o tied.o phony_tied.o late.o absolute.o root.o lone.o written.o linked.so after.h $
  gen/version.h config.hpp gen/data.txt src/beside.h
";

/// What each output's edge waits for beyond what its line says.
fn added(outputs: &[&str]) -> (usize, Vec<Vec<String>>) {
    let mut loader = load::Loader::new();
    loader
        .parse(
            PathBuf::from("build.ninja"),
            format!("{GRAPH}\0").as_bytes(),
        )
        .unwrap();
    let mut graph = loader.graph;
    let ins = |g: &Graph, o: &str| {
        let bid = g.files.by_id[g.files.lookup(o).unwrap()].input.unwrap();
        g.builds[bid].ordering_ins().to_vec()
    };
    let had: Vec<_> = outputs.iter().map(|o| ins(&graph, o)).collect();
    let app = graph.files.lookup("app").unwrap();
    let waiting = order_after_generated_headers(&mut graph, &[app], Path::new("/abs/build"));
    let new = outputs.iter().zip(had).map(|(o, had)| {
        let mut names: Vec<String> = ins(&graph, o)
            .iter()
            .filter(|fid| !had.contains(fid))
            .map(|fid| graph.files.by_id[*fid].name.clone())
            .collect();
        names.sort();
        names
    });
    let new = new.collect();
    let mut states = BuildStates::new(graph.builds.next_id());
    states.want_file(&graph, &mut Vec::new(), app).unwrap();
    (waiting, new)
}

/// Left out: a file that is no header, a header no target needs, and
/// `after.h`, whose own edge waits for this compile.
#[test]
fn a_generated_sources_compile_waits_for_the_headers_it_could_include() {
    let (waiting, new) = added(&["made.o"]);
    assert_eq!(new[0], ["config.hpp", "gen/version.h", "src/beside.h"]);
    assert_eq!(waiting, 7);
}

#[test]
fn only_a_header_in_an_include_directory_or_beside_the_source_is_waited_for() {
    let (_, new) = added(&["tied.o", "absolute.o", "root.o", "lone.o"]);
    assert_eq!(new[0], ["src/beside.h"]);
    assert_eq!(new[1], ["gen/version.h", "src/beside.h"]);
    assert_eq!(
        new[2],
        ["after.h", "config.hpp", "gen/version.h", "src/beside.h"]
    );
    assert_eq!(new[3], ["src/beside.h"]);
}

/// A header the source's own generator waits for exists before the compile
/// runs and is not among its inputs. One behind a phony is.
#[test]
fn a_header_only_the_sources_generator_waits_for_is_added() {
    let (_, new) = added(&["late.o", "phony_tied.o"]);
    assert_eq!(new[0], ["gen/version.h", "src/beside.h"]);
    assert_eq!(new[1], ["src/beside.h"]);
}

/// The driver scans a source that exists, and a command that is no compile
/// reads no header.
#[test]
fn a_written_source_and_a_command_that_is_no_compile_are_left_alone() {
    let (_, new) = added(&["written.o", "linked.so"]);
    assert!(new.iter().all(Vec::is_empty), "{new:?}");
}
