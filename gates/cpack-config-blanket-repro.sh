#!/usr/bin/env bash
# CMAKE'S CPACK CONFIGURATIONS LEAVE THE INPUT BLANKET; A STEP NAMING ONE
# STILL GETS IT.
#
# CPackConfig.cmake and CPackSourceConfig.cmake record the configuration (the
# version, the install prefix, the build path), so a step that takes every
# unnamed build-directory file re-keyed whenever any of it changed, though no
# step reads them unnamed: CMake's package targets run
# `cpack --config ./CPackConfig.cmake`, naming the file. CTestTestfile.cmake
# stays in the blanket, because ctest reads it from its working directory
# without naming it.
#
# Two edges, one emitted derivation each (`-t drv`):
#   pkg.stamp    `cat ./CPackConfig.cmake > $out`: must carry CPackConfig.cmake
#   other.stamp  `cat config.h > $out`: the blanket must carry config.h and
#                CTestTestfile.cmake and neither CPack file
#
# Configuration A, seconds. Needs a builder-rpc-v0 daemon.
#   PASS    both edges as above
#   FAIL    either edge otherwise
#   --control <rev>   driver and task binary from <rev>; a revision before the
#           change carries the CPack files in other.stamp's blanket and FAILs
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CORES=${NN_GATE_CORES:-8}
b() { nice -n 10 nix build --cores "$CORES" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

CONTROL_REV=""
[ "${1:-}" = "--control" ] && CONTROL_REV=${2:?--control needs a revision}
SRC=$REPO
GIT=$(command -v git)
if [ -n "$CONTROL_REV" ]; then
  W=$(mktemp -d -t nn-cpack-wt-XXXXXX)
  "$GIT" -C "$REPO" worktree add -q --detach "$W" "$CONTROL_REV" || exit 2
  SRC=$W; echo "control: driver and task binary built from $CONTROL_REV"
fi
D=$(mktemp -d -t nn-cpack-XXXXXX); S=$D/src; mkdir -p "$S/build"
# One trap for both cleanups; bash keeps only the last one armed.
trap '[ "${KEEP:-}" = 1 ] || rm -rf "$D" || true; [ -z "${W:-}" ] || "$GIT" -C "$REPO" worktree remove --force "$W" >/dev/null 2>&1 || true' EXIT

NN=$(b "$SRC#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the nix-ninja-task binary did not build"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); GR=$(px gnugrep)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

cd "$S/build" || exit 2
printf 'set(CPACK_PACKAGE_VERSION "1.0")\n' > CPackConfig.cmake
printf 'set(CPACK_SOURCE_GENERATOR "TGZ")\n' > CPackSourceConfig.cmake
printf 'add_test(t "t")\n' > CTestTestfile.cmake
printf '#define X 1\n' > config.h
printf 'rule gen\n  command = $cmd\nbuild pkg.stamp: gen\n  cmd = cat ./CPackConfig.cmake > pkg.stamp\nbuild other.stamp: gen\n  cmd = cat config.h > other.stamp\n' > build.ninja
export PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin"
export NIX_NINJA_TASK=$TASK/bin/nix-ninja-task NIX_CONFIG="experimental-features = $F"

emit() {
  nix-ninja -t drv "$1" > "$D/$1.json" 2> "$D/$1.err"; local rc=$?
  [ $rc -eq 0 ] || { echo "NO ANSWER: -t drv $1 rc=$rc"; tail -3 "$D/$1.err"; exit 2; }
}
# A build-directory input is listed in NIX_NINJA_INPUTS as <store path>:<build path>:.
has() { grep -qE "[a-z0-9]{32}-[^\":]*:$2:" "$D/$1.json"; }
emit pkg.stamp; emit other.stamp
p_cpack=$(has pkg.stamp CPackConfig.cmake && echo 1 || echo 0)
o_cfg=$(has other.stamp config.h && echo 1 || echo 0)
o_ctest=$(has other.stamp CTestTestfile.cmake && echo 1 || echo 0)
o_cpack=$(has other.stamp CPackConfig.cmake && echo 1 || echo 0)
o_src=$(has other.stamp CPackSourceConfig.cmake && echo 1 || echo 0)
echo "pkg.stamp carries CPackConfig.cmake=$p_cpack; other.stamp carries config.h=$o_cfg CTestTestfile.cmake=$o_ctest CPackConfig.cmake=$o_cpack CPackSourceConfig.cmake=$o_src"
# The blanket must be on at all, or the absences below read as a pass.
[ "$o_cfg" = 1 ] || { echo "NO ANSWER: other.stamp carries no config.h; the blanket is off"; exit 2; }
if [ "$p_cpack$o_ctest$o_cpack$o_src" = 1100 ]; then
  echo "PASS: the CPack files leave the blanket and a step naming one still carries it"; exit 0
fi
echo "FAIL: expected 1100 for (named CPack, CTest kept, CPack, CPack source), got $p_cpack$o_ctest$o_cpack$o_src"; exit 1
