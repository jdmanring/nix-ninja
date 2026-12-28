use super::{extract_store_paths, store_path_spellings, StoreDir};
use std::path::Path;

// Nix's base-32 alphabet has no e, o, t or u. nixpkgs writes an
// all-'e' hash where it scrubs a reference (remove-references-to), so
// such a string can reach a command line.
const SCRUBBED: &str = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-glibc-2.40";
const VALID: &str = "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-glibc-2.40";

#[test]
fn only_base32_hashes_match() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    assert_eq!(store_path_spellings(&store, VALID).next(), Some(VALID));
    assert_eq!(store_path_spellings(&store, SCRUBBED).next(), None);
}

// Before the alphabet was narrowed the scrubbed path matched, failed to
// parse, and the `?` aborted the whole edge. The valid path is absent
// from the store, so it is skipped by the existence check either way.
#[test]
fn a_scrubbed_hash_does_not_abort_extraction() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let cmdline = format!("gcc -ffile-prefix-map={SCRUBBED}=/x -I{VALID}/include -c a.c");
    let got = extract_store_paths(&store, &cmdline).expect("extraction must not fail");
    assert!(got.is_empty(), "{got:?}");
}

// A name past Nix's length limit matches the pattern and fails to parse;
// it used to abort the edge.
#[test]
fn an_unparseable_match_does_not_abort_extraction() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let long = format!("{VALID}{}", "-x".repeat(120));
    assert_eq!(store_path_spellings(&store, &long).next(), Some(&*long));
    let got = extract_store_paths(&store, &format!("gcc -I{long}/include -c a.c"))
        .expect("extraction must not fail");
    assert!(got.is_empty(), "{got:?}");
}

// A known over-match, recorded as huggingface/nix-ninja records it. A
// store name may contain `=`, so the left side of a prefix map is matched
// with its `=`. That path does not exist and `extract_store_paths` skips
// it; excluding `=` would refuse real names that carry one.
#[test]
fn a_prefix_map_left_side_matches_with_its_equals_sign() {
    let store = StoreDir::new(Path::new("/nix/store")).unwrap();
    let dev = "/nix/store/0c0dpqbqhn4wpp0a1cyl9iw7wl0m5c5x-nix-2.36.0-dev";
    let flags = format!("-isystem {dev}/include -fmacro-prefix-map={dev}={SCRUBBED}");
    let got: Vec<&str> = store_path_spellings(&store, &flags).collect();
    assert_eq!(got, vec![dev.to_owned(), format!("{dev}=")]);
}

/// The scan finds what this expression finds, in every text of up to five of
/// these pieces, for a store directory that can overlap itself too.
#[test]
fn the_scan_finds_what_the_expression_finds() {
    let mut found = 0;
    for dir in ["/nix/store", "/a/a"] {
        let store = StoreDir::new(Path::new(dir)).unwrap();
        let re = regex::Regex::new(&format!(
            r"{dir}\/[0-9a-df-np-sv-z]{{32}}-[0-9a-zA-Z\+\-\._\?=]+"
        ))
        .unwrap();
        let hash = "0123456789abcdfghijklmnpqrsvwxyz";
        let pieces = [
            dir,
            &format!("/{hash}-"),
            "/a",
            "/",
            hash,
            &hash[1..],
            "-",
            "-a.b",
            "\u{e9}",
            "e",
            "=",
            " ",
        ];
        let mut texts = vec![String::new()];
        for _ in 0..5 {
            texts = (texts.iter())
                .flat_map(|t| pieces.iter().map(move |p| format!("{t}{p}")))
                .collect();
            for text in &texts {
                let want: Vec<&str> = re.find_iter(text).map(|m| m.as_str()).collect();
                let got: Vec<&str> = store_path_spellings(&store, text).collect();
                assert_eq!(got, want, "{text}");
                found += got.len();
            }
        }
    }
    assert!(found > 1_000, "{found}");
}
