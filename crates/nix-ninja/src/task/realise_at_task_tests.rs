use super::realise_at_task;

/// On unless one thing turns it off, each alone: the variable at 0, an
/// output derivation, a query.
#[test]
fn on_in_local_mode_unless_turned_off() {
    assert!(realise_at_task(None, false, false));
    assert!(realise_at_task(Some("1"), false, false));
    assert!(!realise_at_task(Some("0"), false, false), "turned off");
    assert!(!realise_at_task(None, true, false), "output derivation");
    assert!(!realise_at_task(None, false, true), "-t drv query");
}
