use super::{may_hold_reference, BuilderRpcClient, Patience, Unsent};
use harmonia_store_content_address::ContentAddressMethodAlgorithm;
use harmonia_store_derivation::derivation::{Derivation, DerivationOutput};
use harmonia_store_derivation::derived_path::SingleDerivedPath;
use harmonia_store_path::{StoreDir, StorePath};
use std::path::Path;

/// A run of 32 is found wherever it lies against the stride, one of 31 never
/// is, and neither is one broken by a character no store hash holds.
#[test]
fn a_run_as_long_as_a_store_hash_is_found_at_every_offset() {
    let hash = "0123456789abcdfghijklmnpqrsvwxyz";
    assert_eq!(hash.len(), 32);
    for before in 0..70 {
        let text = |run: &str| format!("{}{run}{}", "/".repeat(before), "-".repeat(40));
        assert!(may_hold_reference(text(hash).as_bytes()), "{before}");
        assert!(!may_hold_reference(text(&hash[1..]).as_bytes()), "{before}");
        let broken = hash.replace('7', "e");
        assert!(!may_hold_reference(text(&broken).as_bytes()), "{before}");
    }
    assert!(may_hold_reference(hash.as_bytes()), "nothing around it");
    assert!(!may_hold_reference(b""));
}

/// What is held is counted once a file, and given back when it is sent.
#[test]
fn a_file_named_twice_is_held_once() {
    let named: harmonia_store_path::StorePath =
        "00000000000000000000000000000000-a.h".parse().unwrap();
    let mut unsent = Unsent::default();
    unsent.insert(named.clone(), vec![0; 10]);
    unsent.insert(named.clone(), vec![0; 10]);
    assert_eq!((unsent.files.len(), unsent.bytes), (1, 10));
    unsent.remove(&named);
    unsent.remove(&named);
    assert_eq!((unsent.files.len(), unsent.bytes), (0, 0));
}

/// A text names a held file by its store path or, as a derivation's JSON
/// does, by the last component alone.
#[test]
fn a_text_names_the_held_files_whose_paths_stand_in_it() {
    let path = |c: char, name: &str| format!("{}-{name}", c.to_string().repeat(32));
    let mut unsent = Unsent::default();
    let [a, b, gone] = ["a.h", "b.h", "gone.h"].map(|n| path(n.chars().next().unwrap(), n));
    for p in [&a, &b, &gone] {
        unsent.insert(p.parse().unwrap(), vec![0; 10]);
    }
    unsent.remove(&gone.parse().unwrap());
    let named = |text: String| -> Vec<String> {
        let found = unsent.named_in(text.as_bytes());
        found.iter().map(|p| p.to_string()).collect()
    };
    assert_eq!(named(a.clone()), std::slice::from_ref(&a));
    assert_eq!(
        named(format!(
            r#"{{"srcs":["{b}","{gone}"],"x":"/nix/store/{a}/y"}}"#
        )),
        [b.clone(), a.clone()]
    );
    assert_eq!(
        named(format!("{}{a}", "0".repeat(9))),
        std::slice::from_ref(&a)
    );
    for none in [
        String::new(),
        "-".repeat(80),
        a.replace('-', "_"),
        a[1..].into(),
        path('c', "a.h"),
    ] {
        assert!(named(none.clone()).is_empty(), "{none}");
    }
}

/// Every request that names a held file sends the file first. One that does
/// not leaves the store with a path that is not there, which the step reading
/// it finds out and this process does not.
#[test]
fn a_request_that_names_a_held_file_sends_it() {
    let socket = Path::new(super::DEFAULT_DAEMON_SOCKET);
    if !socket.exists() {
        eprintln!("SKIP: no daemon socket");
        return;
    }
    let client = BuilderRpcClient::connect_unix_sized(socket, false, 2).unwrap();
    let store_dir = StoreDir::default();
    let dir = std::env::temp_dir().join(format!("nn-held-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let started = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let add = |name: &str, text: &str| {
        let file = dir.join(name);
        std::fs::write(&file, text).unwrap();
        let md = std::fs::metadata(&file).unwrap();
        client.add_to_store_nar_cached(name, &file, &file, &md, None)
    };
    let text_of = |p: &StorePath| p.to_absolute_path(&store_dir).display().to_string();

    type Request<'a> = (&'a str, &'a dyn Fn(&StorePath));
    let requests: [Request; 7] = [
        ("a text that spells its path", &|p| {
            client
                .add_to_store_text("nn-held-text", text_of(p).as_bytes())
                .unwrap();
        }),
        ("a text that spells its last component", &|p| {
            let json = format!("[\"{p}\"]");
            client
                .add_to_store_text("nn-held-json", json.as_bytes())
                .unwrap();
        }),
        ("a text that refers to it", &|p| {
            let refs = [p.clone()].into_iter().collect();
            client
                .add_to_store_text_referring("nn-held-ref", b"", &refs)
                .unwrap();
        }),
        ("another file that spells its path", &|p| {
            add(&format!("nn-held-by-{p}.h"), &text_of(p)).unwrap();
        }),
        ("a derivation that reads it", &|p| {
            let mut drv = Derivation::new(
                "nn-held".parse().unwrap(),
                b"x86_64-linux"[..].into(),
                b"/bin/sh"[..].into(),
            );
            let out = DerivationOutput::CAFloating(ContentAddressMethodAlgorithm::Text);
            drv.outputs.insert("out".parse().unwrap(), out);
            drv.inputs.insert(SingleDerivedPath::Opaque(p.clone()));
            client.add_drv_to_store(&store_dir, drv).unwrap();
        }),
        ("whether it is valid", &|p| {
            assert!(client.is_valid_path(p).unwrap());
        }),
        ("a build of it", &|p| {
            let built = [SingleDerivedPath::Opaque(p.clone())];
            client
                .build_paths(&store_dir, &built, Patience::Escalating)
                .unwrap();
        }),
    ];
    for (n, (what, request)) in requests.iter().enumerate() {
        let held = match add(&format!("nn-held-{n}.h"), &format!("{started} {n}\n")) {
            Ok(held) => held,
            Err(e) => {
                eprintln!("SKIP: daemon not answering ({e})");
                return;
            }
        };
        let there = held.to_absolute_path(&store_dir);
        assert!(!there.exists(), "{what}: the file is held back");
        request(&held);
        assert!(there.exists(), "{what}: the file was not sent");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A derivation an earlier run added is given the path the daemon gave it,
/// with and without references, and a new one is added.
#[test]
fn a_derivation_already_there_is_not_sent_again() {
    let socket = Path::new(super::DEFAULT_DAEMON_SOCKET);
    if !socket.exists() {
        eprintln!("SKIP: no daemon socket");
        return;
    }
    let store_dir = StoreDir::default();
    let started = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let connect = |in_drv| BuilderRpcClient::connect_unix_sized(socket, in_drv, 2).unwrap();
    // The one that always sends says what the daemon names it.
    let (sends, asks) = (connect(true), connect(false));
    let refs: Vec<StorePath> = match (0..3)
        .map(|n| sends.add_to_store_text(&format!("nn-ref-{n}"), started.to_string().as_bytes()))
        .collect()
    {
        Ok(refs) => refs,
        Err(e) => {
            eprintln!("SKIP: daemon not answering ({e})");
            return;
        }
    };
    for given in 0..=refs.len() {
        let mut drv = Derivation::new(
            "nn-again".parse().unwrap(),
            b"x86_64-linux"[..].into(),
            b"/bin/sh"[..].into(),
        );
        let out = DerivationOutput::CAFloating(ContentAddressMethodAlgorithm::Text);
        drv.outputs.insert("out".parse().unwrap(), out);
        drv.args.push(started.to_string().into_bytes().into());
        let inputs = refs[..given].iter().cloned();
        drv.inputs.extend(inputs.map(SingleDerivedPath::Opaque));
        let (text, all) = super::printed(&store_dir, super::split(drv.clone()));
        assert_eq!(all.len(), given);
        let named = super::text_path(&store_dir, "nn-again.drv".parse().unwrap(), &text, &all);
        let there = named.to_absolute_path(&store_dir);
        assert!(!there.exists());
        assert!(!asks.hold_valid(&named).unwrap());
        assert_eq!(
            asks.add_drv_to_store(&store_dir, drv.clone()).unwrap(),
            named
        );
        assert_eq!(std::fs::read(&there).unwrap(), text);
        assert!(asks.hold_valid(&named).unwrap());
        for client in [&asks, &sends] {
            assert_eq!(
                client.add_drv_to_store(&store_dir, drv.clone()).unwrap(),
                named
            );
        }
        // What it names is there, and is not sent: this is no file.
        for named in &refs[..given] {
            let mut unsent = asks.unsent.write().unwrap();
            unsent.insert(named.clone(), b"no NAR".to_vec());
        }
        asks.add_drv_to_store(&store_dir, drv).unwrap();
        assert!(asks.unsent.read().unwrap().files.is_empty());
    }
}
