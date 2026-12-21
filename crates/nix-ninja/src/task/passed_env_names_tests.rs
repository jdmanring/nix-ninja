use super::passed_env_names;

#[test]
fn nothing_is_passed_unless_asked() {
    assert!(passed_env_names(None, None, false).is_empty());
    assert!(passed_env_names(Some(""), Some("  "), false).is_empty());
}

// A build written for either fork's variable forwards the same names.
#[test]
fn both_list_names_are_read_and_joined_once() {
    assert_eq!(passed_env_names(Some("A B"), None, false), ["A", "B"]);
    assert_eq!(passed_env_names(None, Some("A\nB"), false), ["A", "B"]);
    assert_eq!(
        passed_env_names(Some("A B"), Some("B C"), false),
        ["A", "B", "C"]
    );
}

// The task sources the prelude by this name, so a set prelude is passed
// whether or not a list names it, and only once if one does.
#[test]
fn a_set_prelude_is_passed() {
    assert_eq!(
        passed_env_names(None, None, true),
        ["NIX_NINJA_TASK_PRELUDE"]
    );
    assert_eq!(
        passed_env_names(Some("NIX_NINJA_TASK_PRELUDE A"), None, true),
        ["NIX_NINJA_TASK_PRELUDE", "A"]
    );
}
