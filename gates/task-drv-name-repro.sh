#!/usr/bin/env bash
# A TASK DERIVATION IS NAMED AFTER THE FILE IT BUILDS.
#
# Every task derivation was named `ninja-build`, so a store path or a build
# log line did not say which step it was. The name is now
# `ninja-build-<file name of the first output>`, the marker kept as a prefix
# because readers tell a task derivation from a package's by it. This drives
# one edge for real: `-t drv` must name the derivation after `v.out`, and the
# build must succeed with that name.
#
# Configuration A, seconds. Needs a builder-rpc-v0 daemon.
#   PASS    the emitted derivation is named ninja-build-v.out and the
#           build places v.out
#   FAIL    any other name, or the build fails
#   --control <rev>   builds the driver and task binary from <rev>; a
#           revision before the naming emits ninja-build and FAILs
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
  W=$(mktemp -d -t nn-drvname-wt-XXXXXX)
  "$GIT" -C "$REPO" worktree add -q --detach "$W" "$CONTROL_REV" || exit 2
  SRC=$W; echo "control: driver and task binary built from $CONTROL_REV"
fi
D=$(mktemp -d -t nn-drvname-XXXXXX); S=$D/src; mkdir -p "$S/build"
# One trap for both cleanups; bash keeps only the last one armed.
trap '[ "${KEEP:-}" = 1 ] || rm -rf "$D" || true; [ -z "${W:-}" ] || "$GIT" -C "$REPO" worktree remove --force "$W" >/dev/null 2>&1 || true' EXIT

NN=$(b "$SRC#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the nix-ninja-task binary did not build"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); GR=$(px gnugrep)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

printf 'value=1\n' > "$S/v.txt"
printf 'rule gen\n  command = cat $in > $out\nbuild out/v.out: gen ../v.txt\n' > "$S/build/build.ninja"
cd "$S/build" || exit 2
export PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin"
export NIX_NINJA_TASK=$TASK/bin/nix-ninja-task NIX_CONFIG="experimental-features = $F"

nix-ninja -t drv out/v.out > "$D/drv.json" 2> "$D/drv.err"; rc=$?
[ $rc -eq 0 ] || { echo "FAIL: -t drv rc=$rc"; tail -3 "$D/drv.err"; exit 1; }
# The document is keyed by each derivation's own path; an input's path is
# never a key. PATH holds no sed: cut and an expansion take the name out.
names=$(grep -oE '^  "/nix/store/[a-z0-9]{32}-[^"]*\.drv"' "$D/drv.json" | cut -d- -f2- \
  | while IFS= read -r n; do printf '%s\n' "${n%.drv\"}"; done | sort -u)
[ -n "$names" ] || { echo "NO ANSWER: -t drv printed no derivation name"; head -c 400 "$D/drv.json"; exit 2; }
nix-ninja out/v.out > "$D/build.log" 2>&1; brc=$?
[ $brc -eq 0 ] || { echo "FAIL: build rc=$brc"; grep -E "ABORTED|error" "$D/build.log" | head -3; exit 1; }
got=$(cat out/v.out)

[ -n "$CONTROL_REV" ] && echo "control at $CONTROL_REV: names=$names out='$got'"
if [ "$names" = "ninja-build-v.out" ] && [ "$got" = "value=1" ]; then
  echo "PASS: the task derivation is named ninja-build-v.out and builds"; exit 0
fi
echo "FAIL: derivation name(s) '$names', output '$got'"; exit 1
