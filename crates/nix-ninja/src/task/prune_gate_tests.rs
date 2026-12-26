use super::{header_like, prune_line};
use std::path::Path;

#[test]
fn header_shape_covers_the_c_family_and_nothing_else() {
    for h in ["a.h", "b.hpp", "c.hh", "d.inc", "e.ipp"] {
        assert!(header_like(Path::new(h)), "{h} should be header-shaped");
    }
    for n in ["obj.o", "gen.cc", "main.cpp", "noext"] {
        assert!(
            !header_like(Path::new(n)),
            "{n} is not this ratio's business"
        );
    }
}

/// The arithmetic, and the refusal. A zero numerator is the disjointness
/// signature the first version of this shipped, so the tick must NOT
/// render it as a ratio - "0 used / N declared" reads as N dead headers.
#[test]
fn a_zero_numerator_suppresses_the_ratio_instead_of_reporting_it() {
    assert_eq!(prune_line(0, 0), "", "nothing measured yet prints nothing");
    assert!(
        prune_line(900, 0).contains("SUPPRESSED"),
        "0 used against a nonzero denominator must not print a ratio"
    );
    assert_eq!(
        prune_line(900, 300),
        ", hdrs 300 used / 900 declared (600 prunable)"
    );
    // Used above declared happens on real builds (the two counters are
    // drawn at different sites), so it must refuse the ratio rather than
    // clamp to a reassuring `0 prunable`.
    let over = prune_line(10, 40);
    assert!(over.contains("SUPPRESSED"), "{over}");
    assert!(!over.contains("prunable"), "{over}");
    assert_eq!(
        prune_line(40, 40),
        ", hdrs 40 used / 40 declared (0 prunable)",
        "equal is a real ratio: nothing prunable"
    );
}

/// THE STRUCTURAL GATE, and the reason it reads source rather than
/// calling anything: the defect this replaces had a passing unit test.
/// That test reimplemented the predicate over data it supplied itself,
/// including an overlap between the used and declared sets that the real
/// system guarantees cannot happen. No assertion over supplied data can
/// catch a numerator drawn from the wrong population - only the SITE can.
///
/// So: the used counter must be fed from inside the taken branch of the
/// `input_files.contains` filter, where membership in both sets IS the
/// branch condition, and must never be fed from `discovered_deps`, which
/// that filter defines as the complement of the declared set.
#[test]
fn the_numerator_is_counted_inside_the_filters_taken_branch() {
    let src = include_str!("../task.rs");
    // Built at runtime so this test cannot match its own text.
    let filter = concat!("input_files.", "contains(include.as_path())");
    let counter = concat!("used_", "declared.insert");
    let feed = concat!("USED_", "HEADERS.fetch_add");

    let lines: Vec<&str> = src.lines().collect();
    assert!(
        counter_is_inside_taken_branch(&lines, filter, counter).expect(
            "the discovery filter or its continue moved - re-read \
                         discover_c_includes"
        ),
        "the used counter is not inside the filter's taken branch: it is \
             counting a population the declared set cannot intersect"
    );

    // And the complement must never feed it. Checked on the call's own
    // ARGUMENT rather than its neighborhood: the first version of this
    // scanned six lines either side and failed on the correct code,
    // because the function returns `discovered_deps` three lines below.
    let feeds: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains(feed))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        feeds.len(),
        1,
        "expected exactly one site feeding the used counter"
    );
    let args = lines[feeds[0] + 1..(feeds[0] + 4).min(lines.len())].join(" ");
    assert!(
        args.contains(concat!("used_", "declared.len()")),
        "the used counter is not fed from the deduped declared-and-opened set"
    );
    assert!(
        !args.contains("discovered_deps"),
        "the used counter is fed from discovered_deps, the declared set's complement"
    );
}

/// The negative control. Without it the test above passes on any file
/// containing the two strings in any order, which is how the matcher it
/// replaces was wrong.
#[test]
fn the_gate_rejects_a_count_placed_after_the_continue() {
    let bad = [
        "if input_files.contains(include.as_path()) {",
        "continue;",
        "used_declared.insert(x);",
    ];
    assert_eq!(
        counter_is_inside_taken_branch(
            &bad,
            concat!("contains(include", ".as_path())"),
            concat!("used_", "declared.insert")
        ),
        Ok(false),
        "the gate would accept a counter that can never run"
    );
}

/// The scan BOTH arms above run. It was written twice - once over
/// `task.rs` and once over a synthetic array inside the control - so the
/// control asserted about its own copy and stayed green however the real
/// scan drifted. One function, two callers, which is what makes the
/// control a control.
///
/// `Err` distinguishes "the shape this reads is gone" from "the counter
/// is misplaced"; a bool alone reports a moved filter as a defect in the
/// code it can no longer find.
fn counter_is_inside_taken_branch(
    lines: &[&str],
    filter: &str,
    counter: &str,
) -> Result<bool, String> {
    let at = lines
        .iter()
        .position(|l| l.contains(filter))
        .ok_or_else(|| format!("no line contains {filter}"))?;
    let branch = &lines[at..(at + 8).min(lines.len())];
    let cont = branch
        .iter()
        .position(|l| l.trim() == "continue;")
        .ok_or_else(|| "the filter's taken branch no longer continues".to_string())?;
    Ok(branch[..cont].iter().any(|l| l.contains(counter)))
}
