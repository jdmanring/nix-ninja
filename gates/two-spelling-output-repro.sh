#!/usr/bin/env bash
# ONE OUTPUT, TWO SPELLINGS. An edge may declare the same file relative and
# again absolute under the build directory (CMake lists a custom command's
# byproduct both ways), so the graph holds two nodes for it. The finished
# output was registered under the relative node only; a later step naming the
# absolute spelling missed it and fell through to uploading a file that only
# ever existed in the producer's sandbox:
#
#     canonicalize sub/x.c: No such file or directory
#
# Reproduced with one generator declaring both spellings and one compile
# reading the absolute one. Configuration A.
#
#   fixed driver   -> x.o built, carrying the generated symbol
#   pre-fix driver -> the compile aborts on the canonicalize error
#
# `--control <rev>` builds the driver at a revision before the fix and
# requires that abort; a subject pass without it is evidence about the
# reduction only. Needs a builder-rpc-v0 daemon. Run from a checkout.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CORES=${NN_GATE_CORES:-8}
b() { nice -n 10 nix build --cores "$CORES" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

CONTROL_REV=""
[ "${1:-}" = "--control" ] && CONTROL_REV=${2:?--control needs a revision}

SRC=$REPO
if [ -n "$CONTROL_REV" ]; then
  W=$(mktemp -d -t nn-twospell-wt-XXXXXX)
  git -C "$REPO" worktree add -q --detach "$W" "$CONTROL_REV"
  trap 'git -C "$REPO" worktree remove --force "$W" >/dev/null 2>&1 || true' EXIT
  SRC=$W
  echo "control: driver built from $CONTROL_REV"
fi

NN=$(b "$SRC#nix-ninja"); TASK=$(b "$SRC#nix-ninja-task")
CC=$(px gcc); BU=$(px binutils); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

D=$(mktemp -d -t nn-twospell-XXXXXX)
mkdir -p "$D/build"
cat > "$D/build/build.ninja" <<EOF
rule gen
  command = mkdir -p sub && echo 'int twospell = 42;' > sub/x.c
build sub/x.c $D/build/sub/x.c: gen
rule cc
  command = gcc -c \$in -o \$out
build x.o: cc $D/build/sub/x.c
EOF

cd "$D/build"
set +e
env -i HOME="$D" PATH="$NN/bin:$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $F" \
  "$NN/bin/nix-ninja" x.o > "$D/log" 2>&1
rc=$?
set -e
echo "driver rc=$rc"

if [ -n "$CONTROL_REV" ]; then
  if [ "$rc" != 0 ] && grep -q 'canonicalize sub/x.c' "$D/log"; then
    echo "CONTROL PASS: the pre-fix driver aborts on the absolute spelling's"
    echo "  upload, which is the defect."
    rm -rf "$D"; exit 0
  fi
  echo "CONTROL FAILED: expected the canonicalize abort, got rc=$rc. Either the"
  echo "  revision carries the fix or this reduction does not exercise the class."
  tail -5 "$D/log"; echo "  build dir kept: $D"
  exit 1
fi

if [ "$rc" = 0 ] && "$BU/bin/nm" --defined-only x.o 2>/dev/null | grep -q twospell; then
  echo "PASS: a step naming the absolute spelling of a two-spelling output"
  echo "  received the producer's output."
  rm -rf "$D"; exit 0
fi
echo "FAIL: rc=$rc"; tail -5 "$D/log"; echo "  build dir kept: $D"
exit 1
