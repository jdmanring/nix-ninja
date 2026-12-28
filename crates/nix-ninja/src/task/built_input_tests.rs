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
/// nor a store path the command already names. Over every set of files among
/// two steps' outputs and a source, some of them named by no line, this is the
/// derivation written with placeholders and then changed.
#[test]
fn a_built_input_is_named_by_its_path_everywhere() {
    let store = StoreDir::default();
    let a = output_of("00000000000000000000000000000000-a.o.drv", "a.o");
    let b = output_of("11111111111111111111111111111111-b.o.drv", "b.o");
    let built_a: StorePath = "22222222222222222222222222222222-a.o".parse().unwrap();
    let built_b: StorePath = "33333333333333333333333333333333-b.o".parse().unwrap();
    let source: StorePath = "44444444444444444444444444444444-c.c".parse().unwrap();
    // As long as a placeholder.
    let long: StorePath = "55555555555555555555555555555555-name-is-9"
        .parse()
        .unwrap();
    assert_eq!(store.display(&long).to_string().len(), 53);
    let opaque = |p: &StorePath| SingleDerivedPath::Opaque(p.clone());
    let spelled =
        |i: &SingleDerivedPath| store.display(&StorePathOrPlaceholder::from(i)).to_string();
    let own = Placeholder::standard_output(&"out".parse().unwrap())
        .render()
        .display()
        .to_string();
    let (pa, pb, c) = (spelled(&a), spelled(&b), store.display(&source).to_string());
    let command = format!("ld {pa} {pb} {c} -o {own}");
    let file = |path: &SingleDerivedPath, at: &str| DerivedFile::new(path.clone(), at.into(), None);
    let files = [
        file(&a, "z/a.o"),
        file(&b, "b.o"),
        file(&a, "copy/a.o"),
        file(&opaque(&source), "c.c"),
        file(&opaque(&long), "l.h"),
        // What `b` was built to, given as a source as well.
        file(&opaque(&built_b), "again/b.o"),
    ];
    let named = |text: &str| {
        let text = text.replace(&pa, &store.display(&built_a).to_string());
        text.replace(&pb, &store.display(&built_b).to_string())
    };
    for listed in 0..1 << files.len() {
        let listed = |n: &usize| listed >> n & 1 == 1;
        let lines = (0..files.len()).filter(listed).map(|n| &files[n]);
        let lines = InputLines::new(lines, &store);
        let mut drv = Derivation::new(
            TASK_DRV_NAME.parse().unwrap(),
            "x86_64-linux".to_string().into_bytes().into(),
            "/bin/sh".to_string().into_bytes().into(),
        );
        drv.args.push(command.clone().into_bytes().into());
        let others = [a.clone(), b.clone(), opaque(&source)]
            .into_iter()
            .collect();
        let mut want = drv.clone();
        want.inputs = others;
        let others = want.inputs.clone();
        let order: Vec<_> = lines.write_to(&mut want);
        let text = |v: &[u8]| named(std::str::from_utf8(v).unwrap());
        let inputs = want.inputs.iter().map(|i| match i {
            i if *i == a => built_a.clone(),
            i if *i == b => built_b.clone(),
            i => i.root_path().clone(),
        });

        let all = lines.inputs_with(&others);
        let paths = vec![built_a.clone(), built_b.clone()];
        let given = HashMap::default();
        let (got, got_order) = name_built_inputs(drv, &lines, &given, &all[..2], &all[2..], paths);
        assert_eq!(got_order, order);
        assert_eq!(got.inputs.srcs, inputs.collect());
        assert!(got.inputs.drvs.is_empty());
        assert_eq!(text(&got.args[0]), text(&want.args[0]));
        assert!(!got.args[0].windows(pa.len()).any(|w| w == pa.as_bytes()));
        let env = |env: &std::collections::BTreeMap<_, _>| format!("{env:?}");
        for value in want.env.values_mut() {
            *value = text(value).into_bytes().into();
        }
        assert_eq!(env(&got.env), env(&want.env));
    }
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

/// Wherever it stands in a text, and whatever is about it.
#[test]
fn a_placeholder_is_found_at_every_place() {
    let hash: String = ('a'..='z').chain('a'..='z').collect();
    let holder = format!("/{hash}");
    let names = HashMap::from_iter([(holder.as_bytes(), &b"/nix/store/x-made"[..])]);
    let path = "/nix/store/22222222222222222222222222222222-a.o";
    for before in (0..120).map(|n| "-".repeat(n)).chain([path.into()]) {
        for after in ["", " ", "/include", path] {
            let text = |held: &str| format!("{before}{held}{after}");
            let made = with_built_paths(text(&holder).as_bytes(), &names);
            assert_eq!(made, Some(text("/nix/store/x-made").into_bytes()));
            let short = text(&holder[..52]);
            assert_eq!(with_built_paths(short.as_bytes(), &names), None);
        }
    }
}
