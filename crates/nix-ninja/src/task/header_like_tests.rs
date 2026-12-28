use super::header_like;
use std::path::{Path, PathBuf};

/// The one that mattered. CMake generates `cmake_pch.hxx`, and `.hxx`
/// was in none of the three copies of this list. A generated header
/// reached through a phony would have been dropped from the compile's
/// inputs and the task would have died on its own include, which is the
/// `.ol` regression wearing a different suffix.
#[test]
fn the_cmake_precompiled_header_spelling_is_a_header() {
    assert!(header_like(Path::new(
        "core/CMakeFiles/x.dir/cmake_pch.hxx"
    )));
}

#[test]
fn the_conventional_spellings_are_headers() {
    for h in [
        "a.h", "a.H", "a.hh", "a.hp", "a.hpp", "a.hxx", "a.h++", "a.inc", "a.ipp", "a.inl", "a.tcc",
    ] {
        assert!(header_like(Path::new(h)), "{h} should be header-shaped");
    }
}

/// The filter's purpose, which is why this list is an allowlist rather
/// than an inverted test: expanding a phony otherwise drags generated
/// objects and sources into one translation unit's closure.
#[test]
fn objects_and_sources_are_not_headers() {
    for n in ["a.o", "a.c", "a.cpp", "a.gen.cc", "a.so", "app"] {
        assert!(!header_like(Path::new(n)), "{n} must not be header-shaped");
    }
}

/// Reading the bytes answers as taking the path apart does, over every path of
/// up to seven characters from the ones that decide.
#[test]
fn the_bytes_answer_as_the_components_do() {
    let by_components = |p: &Path| {
        matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("h" | "H" | "hh" | "hp" | "hpp" | "hxx" | "h++" | "inc" | "ipp" | "inl" | "tcc")
        )
    };
    let (mut headers, mut texts) = (0, vec![String::new()]);
    for _ in 0..7 {
        texts = texts
            .iter()
            .flat_map(|t| ["/", ".", "h", "p"].map(|c| format!("{t}{c}")))
            .collect();
        for text in &texts {
            let p = Path::new(text);
            assert_eq!(header_like(p), by_components(p), "{text:?}");
            headers += usize::from(header_like(p));
        }
    }
    assert!(headers > 1000, "{headers}");
    for ext in ["H", "hxx", "h++", "inc", "ipp", "inl", "tcc", "c", "hx"] {
        let p = PathBuf::from(format!("a/b.{ext}"));
        assert_eq!(header_like(&p), by_components(&p), "{ext}");
    }
}
