use super::{may_hold_reference, Unsent};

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
