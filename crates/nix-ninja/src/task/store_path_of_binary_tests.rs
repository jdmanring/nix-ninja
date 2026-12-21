use super::{store_path_of_binary, Scratch, StoreDir};
use std::fs;

const P1: &str = "hjbdq8s5j5dkn2a110sy8zlhfcs4lxsx-tool";
const P2: &str = "yd7b19apvrgy9al2zshyyy50ag983f1a-nodejs";
const P3: &str = "0c0dpqbqhn4wpp0a1cyl9iw7wl0m5c5x-dyndrv";

#[test]
fn the_store_path_is_found_at_any_depth_when_its_bin_runs_the_name() {
    let root = Scratch::new(format!("nn-spob-{}", std::process::id()));
    let store_dir = root.join("store");
    let store = StoreDir::new(&store_dir).unwrap();
    let name = |p: &str| store_dir.join(p).to_string_lossy().into_owned();

    // The usual layout: answered exactly as before.
    fs::create_dir_all(store_dir.join(P1).join("bin")).unwrap();
    fs::write(store_dir.join(P1).join("bin/tool"), "").unwrap();
    let sp = store_path_of_binary(&store, "tool", &store_dir.join(P1).join("bin/tool"));
    assert_eq!(store.display(&sp.unwrap().unwrap()).to_string(), name(P1));

    // npm: bin/npm resolves deep into the same package, whose bin/ holds the name.
    let cli = store_dir
        .join(P2)
        .join("lib/node_modules/npm/bin/npm-cli.js");
    fs::create_dir_all(cli.parent().unwrap()).unwrap();
    fs::write(&cli, "").unwrap();
    fs::create_dir_all(store_dir.join(P2).join("bin")).unwrap();
    fs::write(store_dir.join(P2).join("bin/npm"), "").unwrap();
    let sp = store_path_of_binary(&store, "npm", &cli).unwrap().unwrap();
    assert_eq!(store.display(&sp).to_string(), name(P2));
    // Named by path, its PATH entry does not matter.
    let by_path = cli.to_string_lossy().into_owned();
    assert!(store_path_of_binary(&store, &by_path, &cli)
        .unwrap()
        .is_some());

    // A top-level binary whose package has no bin/ carrying it: refused,
    // since `<store path>/bin` on PATH would not run it.
    fs::create_dir_all(store_dir.join(P3)).unwrap();
    fs::write(store_dir.join(P3).join("nix-ninja"), "").unwrap();
    assert!(
        store_path_of_binary(&store, "nix-ninja", &store_dir.join(P3).join("nix-ninja")).is_err()
    );

    // Outside the store: not ours.
    assert!(store_path_of_binary(&store, "sh", &root.join("bin/sh"))
        .unwrap()
        .is_none());
}
