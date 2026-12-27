use super::*;
use harmonia_store_derivation::placeholder::StorePathOrPlaceholder;

fn output_of(drv: &str, output: &str) -> SingleDerivedPath {
    SingleDerivedPath::Built {
        drv_path: Arc::new(SingleDerivedPath::Opaque(drv.parse().unwrap())),
        output: output.parse().unwrap(),
    }
}

/// Every place a step names another's output takes the path it was built to,
/// and nothing else moves: not the step's own output, which has no path yet,
/// nor a store path the command already names.
#[test]
fn a_built_input_is_named_by_its_path_everywhere() {
    let store = StoreDir::default();
    let a = output_of("00000000000000000000000000000000-a.o.drv", "a.o");
    let b = output_of("11111111111111111111111111111111-b.o.drv", "b.o");
    let built_a: StorePath = "22222222222222222222222222222222-a.o".parse().unwrap();
    let built_b: StorePath = "33333333333333333333333333333333-b.o".parse().unwrap();
    let source: StorePath = "44444444444444444444444444444444-c.c".parse().unwrap();
    let spelled =
        |i: &SingleDerivedPath| store.display(&StorePathOrPlaceholder::from(i)).to_string();
    let own = Placeholder::standard_output(&"out".parse().unwrap())
        .render()
        .display()
        .to_string();

    let mut drv = Derivation::new(
        TASK_DRV_NAME.parse().unwrap(),
        "x86_64-linux".to_string().into_bytes().into(),
        "/bin/sh".to_string().into_bytes().into(),
    );
    drv.inputs = [
        a.clone(),
        b.clone(),
        SingleDerivedPath::Opaque(source.clone()),
    ]
    .into_iter()
    .collect();
    let (pa, pb, c) = (spelled(&a), spelled(&b), store.display(&source).to_string());
    drv.args
        .push(format!("ld {pa} {pb} {c} -o {own}").into_bytes().into());
    drv.env.insert(
        "NIX_NINJA_INPUTS".to_string().into_bytes().into(),
        format!("{pa}:a.o:\n{pa}:copy/a.o:\n{c}:c.c:")
            .into_bytes()
            .into(),
    );

    replace_built_inputs(
        &mut drv,
        &store,
        [(a, built_a.clone()), (b, built_b.clone())].into_iter(),
    );

    let (ra, rb) = (
        store.display(&built_a).to_string(),
        store.display(&built_b).to_string(),
    );
    assert_eq!(
        String::from_utf8_lossy(&drv.args[0]),
        format!("ld {ra} {rb} {c} -o {own}")
    );
    assert_eq!(
        String::from_utf8_lossy(&drv.env[&b"NIX_NINJA_INPUTS"[..]]),
        format!("{ra}:a.o:\n{ra}:copy/a.o:\n{c}:c.c:")
    );
    let inputs: Vec<_> = drv.inputs.iter().cloned().collect();
    let mut want: Vec<_> = [built_a, built_b, source]
        .into_iter()
        .map(SingleDerivedPath::Opaque)
        .collect();
    want.sort();
    assert_eq!(inputs, want);
}

/// Texts put together from placeholders, hashes a byte too short or too long,
/// and paths, against the pattern a placeholder was found by.
#[test]
fn placeholders_are_found_where_the_pattern_found_them() {
    let known = [
        format!("/{}", "1a".repeat(26)),
        format!("/{}", "z".repeat(52)),
    ];
    let names = known
        .iter()
        .zip(["/nix/store/x-one", "/nix/store/y-two-and-a-longer-name"])
        .map(|(from, to)| (from.as_bytes(), to.as_bytes()))
        .collect();
    let pieces = [
        known[0].clone(),
        known[1].clone(),
        format!("/{}", "0b".repeat(26)),
        "z".repeat(51),
        "/".to_string(),
        "a".to_string(),
        ":gen/a.h:\n".to_string(),
        "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-src".to_string(),
        "\u{e9}A".to_string(),
    ];
    let shape = regex::bytes::Regex::new("/[0-9a-z]{52}").unwrap();
    let mut changed = 0;
    for mut at in 0..pieces.len().pow(5) {
        let mut text = String::new();
        for _ in 0..5 {
            text += &pieces[at % pieces.len()];
            at /= pieces.len();
        }
        let text = text.as_bytes();
        let names: &rustc_hash::FxHashMap<&[u8], &[u8]> = &names;
        let want = shape.replace_all(text, |c: &regex::bytes::Captures| {
            names.get(&c[0]).map_or(c[0].to_vec(), |path| path.to_vec())
        });
        let got = super::with_built_paths(text, names);
        changed += usize::from(got.is_some());
        assert_eq!(got.is_some(), *want != *text);
        assert!(got.as_deref().unwrap_or(text) == &want[..]);
    }
    assert!(changed > 1000, "{changed}");
}

/// A step runs in as many of the build directory's own names as its files
/// climb, the deepest it was told of.
#[test]
fn a_step_runs_below_the_names_its_files_climb_over() {
    let told = |build_dir: &str, climbs: &[usize]| {
        let mut drv = Derivation::new("step".parse().unwrap(), "x".into(), "/b".into());
        drv.args.push(b"cc -c u.c"[..].into());
        for climb in climbs {
            mirror_build_dir(&mut drv, Path::new(build_dir), *climb).unwrap();
        }
        let args = drv.args.iter().skip(1);
        let args = args.map(|a| String::from_utf8(a.to_vec()).unwrap());
        args.collect::<Vec<_>>().join(" ")
    };
    let on_a_host = |climbs: &[usize]| told("/home/me/p/src", climbs);
    assert_eq!(on_a_host(&[0, 0]), "");
    assert_eq!(on_a_host(&[0, 1]), "--build-dir /build/source/src");
    assert_eq!(on_a_host(&[1, 2]), "--build-dir /build/source/p/src");
    assert_eq!(on_a_host(&[2, 1]), "--build-dir /build/source/p/src");
    assert_eq!(told("/build/p/src", &[0, 1]), "--build-dir /build/p/src");
    let mut drv = Derivation::new("step".parse().unwrap(), "x".into(), "/b".into());
    assert!(mirror_build_dir(&mut drv, Path::new("/src"), 3).is_err());
}
