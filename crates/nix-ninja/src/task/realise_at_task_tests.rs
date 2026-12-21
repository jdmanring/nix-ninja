use super::realise_at_task;

/// On only with both variables, in local mode, outside a query. Each
/// clause has a case where it alone turns the answer off, so dropping
/// any one of them fails here.
#[test]
fn needs_knob_materialize_all_local_mode_and_no_query() {
    assert!(realise_at_task(true, true, false, false));
    assert!(!realise_at_task(false, true, false, false), "knob unset");
    assert!(
        !realise_at_task(true, false, false, false),
        "without MATERIALIZE_ALL it would build outputs nothing places"
    );
    assert!(
        !realise_at_task(true, true, true, false),
        "output derivation"
    );
    assert!(!realise_at_task(true, true, false, true), "-t drv query");
}
