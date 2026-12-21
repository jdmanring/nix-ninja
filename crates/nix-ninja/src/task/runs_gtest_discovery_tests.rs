use super::runs_gtest_discovery;

/// libjxl's real link edge names only the generated discovery script;
/// the module is the script's first line.
#[test]
fn the_module_is_found_in_the_script_not_the_command() {
    let cmd = ": && g++ a.o -o lib/tests/gain_map_test && cd /build/source/build/lib && /nix/store/x-cmake-4.4.3/bin/cmake -P /build/source/build/lib/gain_map_test_9cf322f2_discovery.cmake --";
    let script = "include(\"/nix/store/x-cmake-4.4.3/share/cmake-4.4/Modules/GoogleTestAddTests.cmake\")\ngtest_discover_tests_impl(\n  TEST_TARGET [==[gain_map_test]==]\n";
    assert!(!runs_gtest_discovery(cmd, None));
    assert!(runs_gtest_discovery(cmd, Some(script)));
    assert!(runs_gtest_discovery(
        "cmake -D TEST_TARGET=t -P /x/GoogleTestAddTests.cmake",
        None
    ));
    assert!(!runs_gtest_discovery(cmd, Some("set(X 1)\n")));
}
