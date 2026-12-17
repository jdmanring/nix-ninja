#!/usr/bin/env bash
# mkCMakePackage's useConfigureCache, the three things it must do.
#
# CMake configures on a copy of the source whose non-build-system files are
# empty (configure-src.nix), so a source edit leaves the cached configuration
# alone; CMake writes absolute paths, so the copy unpacks under the source's
# own name.
#
#   1. A project whose configure reads a stubbed file (configure_file over
#      greeting.txt) fails before the driver runs, naming greeting.txt: the
#      configure derivation records a checksum of every file CMake lists as
#      read (the RERUN_CMAKE edge), and the build compares them.
#      The same with a nested build directory (build/x), where the source
#      root is not the build directory's parent.
#   2. A project with no such read builds and runs on the cached tree.
#   3. Editing that project's main.cpp builds it again without configuring
#      again: the second build's log has no `cmake` run in a configure
#      derivation.
#
# Configuration C (DRV mode): needs a builder-rpc-v0 daemon. Minutes cold.
# NN_GATE_REV=<rev> takes the helper from that revision (default HEAD). At a
# revision without the option, step 1 fails on the unknown attribute: that is
# not a control. The control for step 1 is the check removed, which builds.
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$(readlink -f "$0")")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
REV=${NN_GATE_REV:-$(git -C "$REPO" rev-parse HEAD)}
FLAKE="git+file://$REPO?rev=$REV"
D=$(mktemp -d -t nn-cmakecfg-XXXXXX)
trap '[ "${KEEP:-}" = 1 ] || rm -rf "$D" || true' EXIT
nb() { nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }
pkg() { # dir name [extra attributes]
  printf '%s' "let f = builtins.getFlake \"$FLAKE\";
    pkgs = import f.inputs.nixpkgs { system = builtins.currentSystem; overlays = [ f.overlays.internal ]; };
    in (pkgs.mkCMakePackage { name = \"$2\"; src = $1; target = \"hello\"; useConfigureCache = true; ${3:-} }).target"
}
echo "helper from $REV"

mkdir -p "$D/reads"
cat > "$D/reads/CMakeLists.txt" <<'EOF'
cmake_minimum_required(VERSION 3.20)
project(nn_cfg_reads CXX)
configure_file(greeting.txt greeting.h COPYONLY)
add_executable(hello main.cpp)
target_include_directories(hello PRIVATE ${CMAKE_CURRENT_BINARY_DIR})
EOF
printf '#define GREETING "Hello"\n' > "$D/reads/greeting.txt"
# An empty greeting.h still compiles, so a missing check builds the stale
# value silently, which is the failure this step exists for.
printf '#include <cstdio>\n#include "greeting.h"\n#ifndef GREETING\n#define GREETING ""\n#endif\nint main() { std::puts(GREETING); }\n' > "$D/reads/main.cpp"
log=$(nb --impure --expr "$(pkg "$D/reads" nn-cmake-cfg-reads)" 2>&1); rc=$?
if [ $rc -eq 0 ]; then
  echo "FAIL: the project whose configure reads greeting.txt built; its cached configuration carries the stub's empty file"
  exit 1
fi
case "$log" in
  *"greeting.txt: FAILED"*"cached configuration is stale"*) echo "step 1: stale read refused, naming greeting.txt" ;;
  *) echo "FAIL: the build failed (rc=$rc) without naming greeting.txt as stale:"
     printf '%s\n' "$log" | tail -8; exit 1 ;;
esac
log=$(nb --impure --expr "$(pkg "$D/reads" nn-cmake-cfg-reads-nested 'cmakeBuildDir = "build/x"; cmakeDir = "../..";')" 2>&1); rc=$?
case "$rc:$log" in
  0:*) echo "FAIL: with build directory build/x the project reading greeting.txt built; the read list missed the source"; exit 1 ;;
  *"greeting.txt: FAILED"*"cached configuration is stale"*) echo "step 1b: refused with a nested build directory too" ;;
  *) echo "FAIL: with build directory build/x the build failed (rc=$rc) without naming greeting.txt:"
     printf '%s\n' "$log" | tail -8; exit 1 ;;
esac

mkdir -p "$D/edit"
# The nonce makes this run's configure derivation new, so the first build
# must show it; without it an earlier run's configuration is reused and the
# reading below has nothing to compare.
cat > "$D/edit/CMakeLists.txt" <<EOF
cmake_minimum_required(VERSION 3.20)
project(nn_cfg_edit CXX)
# nonce ${D##*/}
add_executable(hello main.cpp)
EOF
printf '#include <cstdio>\nint main() { std::puts("first"); }\n' > "$D/edit/main.cpp"
out=$(nb --impure --expr "$(pkg "$D/edit" nn-cmake-cfg-edit)" 2> "$D/first.log") || {
  echo "FAIL: the project with no stale read did not build:"; tail -8 "$D/first.log"; exit 1; }
got=$("$out/hello"); [ "$got" = first ] || { echo "FAIL: it printed '$got', not 'first'"; exit 1; }
grep -c -- '-configure.drv' "$D/first.log" > /dev/null || {
  echo "FAIL: the first build shows no configure derivation, so step 3 could not tell a reuse"; exit 1; }
echo "step 2: built and ran on the cached tree"

printf '#include <cstdio>\nint main() { std::puts("second"); }\n' > "$D/edit/main.cpp"
out=$(nb -L --impure --expr "$(pkg "$D/edit" nn-cmake-cfg-edit)" 2> "$D/second.log") || {
  echo "FAIL: the edited project did not build:"; tail -8 "$D/second.log"; exit 1; }
got=$("$out/hello"); [ "$got" = second ] || { echo "FAIL: the edit printed '$got', not 'second'"; exit 1; }
configured=$(grep -c -- '-- Configuring done' "$D/second.log" || true)
if [ "$configured" != 0 ]; then
  echo "FAIL: the edit configured again ($configured run(s) of cmake in the second build)"; exit 1
fi
echo "step 3: an edit to main.cpp rebuilt without configuring"

if ! nb "$FLAKE#legacyPackages.x86_64-linux.example-cmake-hello-cached-configure" > "$D/ex.log" 2>&1; then
  echo "FAIL: example-cmake-hello-cached-configure did not build at $REV:"; tail -5 "$D/ex.log"; exit 1
fi
echo "PASS: a stale configure read fails naming greeting.txt, also from a nested build directory, a clean project builds and an edit does not configure again; example-cmake-hello-cached-configure builds"
