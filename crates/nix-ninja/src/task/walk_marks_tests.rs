//! The marks one step's input walk keeps are that step's alone.

use super::WalkMarks;
use n2::graph::FileId;

/// A declared id is not a met one and a met id is not a declared one; an id
/// is met once; the next step starts with neither, for an id marked before
/// and for one never marked. Dropping the step count, or keeping one mark
/// for both, fails an assertion.
#[test]
fn marks_last_one_step_and_the_two_kinds_are_apart() {
    let (a, b, far) = (FileId::from(3), FileId::from(4), FileId::from(900));
    let mut marks = WalkMarks::default();
    marks.next_step();
    marks.declare(a);
    assert!(marks.declared(a) && !marks.declared(b) && !marks.declared(far));
    assert!(marks.first_visit(a), "declaring an id is not meeting it");
    assert!(!marks.first_visit(a), "an id is met once");
    assert!(
        marks.first_visit(b) && !marks.declared(b),
        "meeting an id does not declare it"
    );
    assert!(marks.first_visit(far) && !marks.first_visit(far));

    marks.next_step();
    assert!(!marks.declared(a), "a declaration ends with its step");
    assert!(marks.first_visit(a) && marks.first_visit(b) && marks.first_visit(far));
    marks.declare(far);
    assert!(marks.declared(far) && !marks.declared(a));
}

/// When the step count runs out the marks are dropped with it. Counting on
/// from 1 over marks that were kept would read an old step's as this one's.
#[test]
fn marks_are_dropped_when_the_step_count_runs_out() {
    let (a, b) = (FileId::from(3), FileId::from(4));
    let mut marks = WalkMarks::default();
    marks.next_step();
    marks.declare(a);
    marks.step = u32::MAX;
    marks.declare(b);
    marks.next_step();
    assert!(
        !marks.declared(a),
        "marked at step 1, which is counted again"
    );
    assert!(!marks.declared(b) && marks.first_visit(a));
}
