use super::*;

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
