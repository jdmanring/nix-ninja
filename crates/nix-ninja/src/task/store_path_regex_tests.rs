use super::{extract_store_paths, store_path_regex, StoreDir};
use std::path::Path;

// Nix's base-32 alphabet has no e, o, t or u. nixpkgs writes an
// all-'e' hash where it scrubs a reference (remove-references-to), so
// such a string can reach a command line.
const SCRUBBED: &str = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-glibc-2.40";
const VALID: &str = "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-glibc-2.40";

#[test]
fn only_base32_hashes_match() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let re = store_path_regex(&store).unwrap();
    assert!(re.is_match(VALID));
    assert!(!re.is_match(SCRUBBED));
}

// Before the alphabet was narrowed the scrubbed path matched, failed to
// parse, and the `?` aborted the whole edge. The valid path is absent
// from the store, so it is skipped by the existence check either way.
#[test]
fn a_scrubbed_hash_does_not_abort_extraction() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let re = store_path_regex(&store).unwrap();
    let cmdline = format!("gcc -ffile-prefix-map={SCRUBBED}=/x -I{VALID}/include -c a.c");
    let got = extract_store_paths(&store, &re, &cmdline).expect("extraction must not fail");
    assert!(got.is_empty(), "{got:?}");
}

// A name past Nix's length limit matches the pattern and fails to parse;
// it used to abort the edge.
#[test]
fn an_unparseable_match_does_not_abort_extraction() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let re = store_path_regex(&store).unwrap();
    let long = format!("{VALID}{}", "-x".repeat(120));
    assert!(re.is_match(&long));
    let got = extract_store_paths(&store, &re, &format!("gcc -I{long}/include -c a.c"))
        .expect("extraction must not fail");
    assert!(got.is_empty(), "{got:?}");
}

// A KNOWN OVER-MATCH, recorded as huggingface/nix-ninja records it. A
// store name may contain `=`, so the left side of a prefix map is matched
// with its `=`. That path does not exist and `extract_store_paths` skips
// it; excluding `=` would refuse real names that carry one.
#[test]
fn a_prefix_map_left_side_matches_with_its_equals_sign() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let re = store_path_regex(&store).unwrap();
    let dev = "/nix/store/0c0dpqbqhn4wpp0a1cyl9iw7wl0m5c5x-nix-2.36.0-dev";
    let flags = format!("-isystem {dev}/include -fmacro-prefix-map={dev}={SCRUBBED}");
    let got: Vec<&str> = re.find_iter(&flags).map(|m| m.as_str()).collect();
    assert_eq!(got, vec![dev.to_owned(), format!("{dev}=")]);
}

/// The pattern is kept by store directory, so a second directory gets its
/// own and the first is still the first's when asked again.
#[test]
fn each_store_directory_keeps_its_own_pattern() {
    let other = VALID.replace("/nix/store", "/gnu/store");
    let nix = store_path_regex(&StoreDir::new(Path::new("/nix/store")).unwrap()).unwrap();
    let gnu = store_path_regex(&StoreDir::new(Path::new("/gnu/store")).unwrap()).unwrap();
    let again = store_path_regex(&StoreDir::new(Path::new("/nix/store")).unwrap()).unwrap();
    assert!(nix.is_match(VALID) && !nix.is_match(&other));
    assert!(gnu.is_match(&other) && !gnu.is_match(VALID));
    assert!(again.is_match(VALID) && !again.is_match(&other));
}
