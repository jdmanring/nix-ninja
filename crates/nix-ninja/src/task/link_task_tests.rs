use super::{is_link_task, task_admission_weight};

/// A shared-library link is one: the shape this whole change exists for.
#[test]
fn a_shared_link_is_a_link_task() {
    assert!(is_link_task(
        Some("c++ a.o b.o -o libfoo.so"),
        ["libfoo.so"].into_iter(),
    ));
    assert!(is_link_task(Some("cc a.o -o hello"), ["hello"].into_iter()));
}

/// krb5 COMPILES to a `.so` suffix, so the name half alone calls it a
/// link. The command half excludes it: this is the case the two-half
/// form exists for.
#[test]
fn a_so_suffixed_compile_is_not_a_link_task() {
    assert!(!is_link_task(
        Some("gcc -c threads.c -o threads.so"),
        ["threads.so"].into_iter(),
    ));
}

/// Meson objects under `<target>.so.p/` are objects, not links.
#[test]
fn a_meson_target_object_is_not_a_link_task() {
    assert!(!is_link_task(
        Some("cc -c word1lib.c -o libword1.so.p/word1lib.c.o"),
        ["libword1.so.p/word1lib.c.o"].into_iter(),
    ));
}

/// A `-c` directly after a shell is not evidence of a compile
/// (`command_is_compile`), so a shell-wrapped link stays a link.
#[test]
fn a_shell_wrapped_link_is_a_link_task() {
    assert!(is_link_task(
        Some("sh -c 'cc a.o -o libfoo.so'"),
        ["libfoo.so"].into_iter(),
    ));
}

/// No outputs is not a link task.
#[test]
fn no_outputs_is_not_a_link_task() {
    assert!(!is_link_task(
        Some("c++ a.o -o libfoo.so"),
        std::iter::empty()
    ));
}

/// THE WIRING. A link takes the whole budget however few inputs it
/// declares; a compile keeps the input-count weight. Reverting the
/// call site to `admission_weight` gives the link weight 1 and fails
/// the first assertion.
#[test]
fn links_take_the_whole_budget_compiles_keep_their_weight() {
    assert_eq!(
        task_admission_weight(
            Some("c++ a.o b.o -o libfoo.so"),
            ["libfoo.so"].into_iter(),
            2,
            8,
            super::INPUTS_PER_WEIGHT
        ),
        8
    );
    assert_eq!(
        task_admission_weight(
            Some("gcc -c threads.c -o threads.so"),
            ["threads.so"].into_iter(),
            2,
            8,
            super::INPUTS_PER_WEIGHT
        ),
        super::admission_weight(2, 8, super::INPUTS_PER_WEIGHT)
    );
}

/// THE KNOB'S WIRING. A 3,000-input compile takes the whole budget of 6
/// at the default and weight 2 at 1,600 inputs per unit, so a call site
/// that drops `per_weight` fails the second assertion.
#[test]
fn inputs_per_weight_reaches_a_compile_and_not_a_link() {
    let compile = |per| {
        task_admission_weight(
            Some("g++ -c big.cc -o big.o"),
            ["big.o"].into_iter(),
            3000,
            6,
            per,
        )
    };
    assert_eq!(compile(super::INPUTS_PER_WEIGHT), 6);
    assert_eq!(compile(1600), 2);
    assert_eq!(
        task_admission_weight(
            Some("c++ a.o -o libfoo.so"),
            ["libfoo.so"].into_iter(),
            3000,
            6,
            1600
        ),
        6,
        "a link keeps the whole budget whatever the knob says"
    );
}

/// Unset keeps the constant; zero, a sign or a word is refused rather
/// than read as unset.
#[test]
fn inputs_per_weight_parses_or_refuses() {
    use super::{inputs_per_weight, INPUTS_PER_WEIGHT};
    assert_eq!(inputs_per_weight(None), Ok(INPUTS_PER_WEIGHT));
    assert_eq!(inputs_per_weight(Some("1600")), Ok(1600));
    assert_eq!(inputs_per_weight(Some(" 1600 ")), Ok(1600));
    for bad in ["0", "-5", "", "many", "1.5"] {
        assert!(inputs_per_weight(Some(bad)).is_err(), "{bad:?} accepted");
    }
}
