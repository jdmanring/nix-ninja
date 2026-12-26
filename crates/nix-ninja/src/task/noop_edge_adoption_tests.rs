use super::*;

fn graph_of(text: &str) -> n2::graph::Graph {
    let mut loader = n2::load::Loader::new();
    let content = format!("{text}\0");
    loader
        .parse(PathBuf::from("build.ninja"), &content)
        .unwrap();
    loader.graph
}

fn adopted(g: &n2::graph::Graph) -> Vec<(String, Vec<String>)> {
    noop_edge_adoptions(g)
        .0
        .into_iter()
        .map(|(p, outs)| {
            let first = g.builds[p].outs()[0];
            (
                g.files.by_id[first].name.clone(),
                outs.iter()
                    .map(|f| g.files.by_id[*f].name.clone())
                    .collect(),
            )
        })
        .collect()
}

/// qemu 11.1.2's two edges, as its build.ninja spells them: qapi-gen
/// writes `tests/include/` beside its declared outputs, and the no-op
/// `QAPI test (include)` target declares those files.
#[test]
fn a_noop_edge_hands_its_outputs_to_the_edge_that_writes_them() {
    let head = "
rule CUSTOM_COMMAND
  command = $COMMAND
build tests/test-qapi-types.c tests/test-qapi-types.h: CUSTOM_COMMAND ../tests/qapi-schema/qapi-schema-test.json | /build/q/build/pyvenv/bin/python3
  COMMAND = /build/q/build/pyvenv/bin/python3 /build/q/scripts/qapi-gen.py -o /build/q/build/tests -b -p test- ../tests/qapi-schema/qapi-schema-test.json --suppress-tracing
build other.c: CUSTOM_COMMAND other.in
  COMMAND = gen other.in other.c
";
    let edge = |cmd: &str, ins: &str| {
        format!(
                "{head}build tests/include/test-qapi-types-sub-module.c tests/include/test-qapi-types-sub-module.h: CUSTOM_COMMAND {ins} | /build/q/build/pyvenv/bin/python3\n  COMMAND = {cmd}\n"
            )
    };
    let real = edge(
        "/build/q/build/pyvenv/bin/python3 -c ''",
        "tests/test-qapi-types.c tests/test-qapi-types.h",
    );
    assert_eq!(
        adopted(&graph_of(&real)),
        vec![(
            "tests/test-qapi-types.c".to_string(),
            vec![
                "tests/include/test-qapi-types-sub-module.c".to_string(),
                "tests/include/test-qapi-types-sub-module.h".to_string(),
            ]
        )]
    );
    // CONTROLS: a command that writes, and inputs from two producers.
    let writes = edge(
        "/build/q/build/pyvenv/bin/python3 -c 'open(\"x\",\"w\")'",
        "tests/test-qapi-types.c tests/test-qapi-types.h",
    );
    assert!(adopted(&graph_of(&writes)).is_empty());
    let two = edge(
        "/build/q/build/pyvenv/bin/python3 -c ''",
        "tests/test-qapi-types.c other.c",
    );
    assert!(adopted(&graph_of(&two)).is_empty());
    let source = edge("/build/q/build/pyvenv/bin/python3 -c ''", "other.in");
    assert!(adopted(&graph_of(&source)).is_empty());
    // The adopted edge is not also scheduled as a phony.
    assert!(noop_edge_adoptions(&graph_of(&real)).1.is_empty());
}

/// nss 3.125.1's signing action as gyp writes it with FIPS off: a
/// `cd ../../; true` over four `.chk` outputs, its inputs the four
/// libraries four link edges write. No edge writes a `.chk`, so the edge
/// is returned to be scheduled as a phony and nothing is adopted.
/// Control: the same edge with a command that writes.
#[test]
fn a_noop_edge_no_producer_covers_is_returned_unwritten() {
    let o = "/nix/store/z69sy5rx2wj9zg2d3k715ppaaq3b9ky0-nss-3.125.1/lib";
    let graph = |cmd: &str| {
        let mut t = String::from("rule link\n  command = gcc -shared -o $out $in\n");
        for l in ["freebl3", "freeblpriv3", "nssdbm3", "softokn3"] {
            t.push_str(&format!("build {o}/lib{l}.so: link {l}.o\n"));
        }
        t.push_str(&format!(
                "rule sign\n  command = {cmd}\n  restat = 1\n\
                 build {o}/libfreebl3.chk {o}/libfreeblpriv3.chk {o}/libnssdbm3.chk {o}/libsoftokn3.chk: sign \
                 {o}/libfreebl3.so {o}/libfreeblpriv3.so {o}/libnssdbm3.so {o}/libsoftokn3.so || {o}/../bin/shlibsign\n"
            ));
        graph_of(&t)
    };
    let g = graph("cd ../../; true");
    let (adoptions, unwritten) = noop_edge_adoptions(&g);
    assert!(adoptions.is_empty());
    let names: Vec<&str> = unwritten
        .iter()
        .map(|b| g.files.by_id[g.builds[*b].outs()[0]].name.as_str())
        .collect();
    assert_eq!(names, vec![format!("{o}/libfreebl3.chk").as_str()]);
    assert!(noop_edge_adoptions(&graph("cd ../../; shlibsign -i x"))
        .1
        .is_empty());
}

#[test]
fn a_noop_command_is_one_that_writes_nothing() {
    for c in [
        "true",
        "/usr/bin/true",
        ":",
        "python3 -c ''",
        "/x/bin/python3.13 -c pass",
        "cd ../../; true",
        "cd ../.. && true",
        "cd out ; :",
        // Every way the last word can be written.
        "true \n",
        "tr'ue'",
        "tru\\e",
        "python3 -c \"\"",
        "python3 -c pass\\ ",
        "true # nothing to do",
    ] {
        assert!(is_noop_command(c), "{c}");
    }
    for c in [
        "true x",
        "python3 -c 'print(1)'",
        "python3 gen.py",
        "cp a b",
        "sh -c ''",
        "cd ../../; shlibsign -i x",
        "cd ../../",
        "cd;",
        // An operator inside the directory word is more commands.
        "cd out;make; true",
        "cd out&&make && true",
        "cd src;./configure ; true",
        // A program whose name only starts with python.
        "python-helper -c pass",
        // A project's own script named true.
        "./true",
        "scripts/true",
    ] {
        assert!(!is_noop_command(c), "{c}");
    }
}
