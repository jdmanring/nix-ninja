#!/usr/bin/env bash
# THE FORWARDED ENVIRONMENT TRAVELS AS ONE REFERENCE. A task names the store
# paths its forwarded variables carry through one text object that refers to
# all of them, and the sandbox must still hold their closure.
#
# One generator reads a file from each of two store paths that the forwarded
# NIX_CFLAGS_COMPILE names (and its own command line names again). Asserted:
#   - the emitted derivation names one nix-ninja-environment path and neither
#     package directly;
#   - the generator's output holds both files, so the environment object
#     carried both closures into the sandbox.
# A GENERATOR, NOT A COMPILE: a compile's include discovery names each
# header's package directly, which carries it with or without the
# environment object and let a break of the object pass.
# A second edge writes $SOURCE_DATE_EPOCH: the task must see the value the
# driver was run with, the date every date-stamping tool reads. A third writes
# $PYTHONHASHSEED, which Python's setup hook pins so that a script walking a
# set writes the same order every run (qemu's decoders).
# A plain compile must carry none of XDG_DATA_DIRS, NIX_LDFLAGS and
# PYTHONHASHSEED, which no compiler reads, and must still compile; the same
# compile behind `env sh -c`, which could run anything, keeps all three.
# Control: `unread_by_a_compile` made false gives the plain compile 3 of 3.
# Configuration A. A break that uploads the object without its references
# fails here (mutation recorded beside the commit).
# Needs a builder-rpc-v0 daemon. Run from a checkout.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CORES=${NN_GATE_CORES:-8}
b() { nice -n 10 nix build --cores "$CORES" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

NN=$(b "$REPO#nix-ninja"); TASK=$(b "$REPO#nix-ninja-task")
CC=$(px gcc); BU=$(px binutils); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
JQ=$(px jq.bin); ZD=$(px zlib.dev); BZ=$(px bzip2.dev)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

D=$(mktemp -d -t nn-fwdenv-XXXXXX)
mkdir -p "$D/build"
cat > "$D/build/build.ninja" <<EOF
rule gen
  command = cat $ZD/include/zlib.h $BZ/include/bzlib.h > \$out
build both.h: gen
rule epoch
  command = printf %s "\$\$SOURCE_DATE_EPOCH" > \$out
build epoch.txt: epoch
rule seed
  command = printf %s "\$\$PYTHONHASHSEED" > \$out
build seed.txt: seed
rule cc
  command = gcc -I$ZD/include -c \$in -o \$out
build plain.o: cc ../x.c
rule shcc
  command = env sh -c 'gcc -I$ZD/include -c \$in -o \$out'
build wrapped.o: shcc ../x.c
EOF
echo '#include <zlib.h>
int x = Z_OK;' > "$D/x.c"
# SOURCE_DATE_EPOCH is not a path: it reaches a task by name, and a task
# that never sees it stamps the day it runs (tinysparql's man pages).
EPOCH=1757721600

cd "$D/build"
run() {
  env -i HOME="$D" PATH="$NN/bin:$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $F" \
    NIX_CFLAGS_COMPILE="-isystem $ZD/include -isystem $BZ/include" \
    XDG_DATA_DIRS="$JQ/share" NIX_LDFLAGS="-L$JQ/lib" \
    SOURCE_DATE_EPOCH="$EPOCH" PYTHONHASHSEED=0 \
    "$NN/bin/nix-ninja" "$@"
}
set +e
run -t drv both.h > "$D/drv.json" 2> "$D/drv.err"; drc=$?
run both.h > "$D/log" 2>&1; rc=$?
run epoch.txt > "$D/epoch.log" 2>&1; erc=$?
run seed.txt > "$D/seed.log" 2>&1; src=$?
unread() { run -t drv "$1" 2>> "$D/drv.err" | "$JQ/bin/jq" '[.. | objects | .env? // empty | keys[] | select(. == "XDG_DATA_DIRS" or . == "NIX_LDFLAGS" or . == "PYTHONHASHSEED")] | length'; }
plain=$(unread plain.o); wrapped=$(unread wrapped.o)
run plain.o > "$D/plain.log" 2>&1; prc=$?
set -e
echo "-t drv rc=$drc, build rc=$rc"

fail=0
if [ "$drc" != 0 ]; then
  echo "FAIL: -t drv exited $drc"; tail -3 "$D/drv.err"; fail=1
else
  # Every store path the emitted derivation names as an input source.
  # Spelled as store BASENAMES in this JSON, so compare basenames.
  srcs=$("$JQ/bin/jq" -r '[.. | objects | .inputs? // empty | .srcs? // empty | .[]] | .[]' "$D/drv.json" | sed 's|.*/||' | sort -u)
  envs=$(printf '%s\n' "$srcs" | grep -c -- '-nix-ninja-environment$' || true)
  direct=$(printf '%s\n' "$srcs" | grep -cxF -e "${ZD##*/}" -e "${BZ##*/}" || true)
  echo "input sources: $(printf '%s\n' "$srcs" | grep -c . || true), environment paths: $envs, packages named directly: $direct"
  [ "$envs" = 1 ] || { echo "FAIL: expected one environment path"; fail=1; }
  [ "$direct" = 0 ] || { echo "FAIL: a forwarded package is still named directly"; fail=1; }
fi
if [ "$rc" != 0 ] || ! grep -q ZLIB_VERSION both.h 2>/dev/null || ! grep -q BZ_OK both.h; then
  echo "FAIL: the generator did not read both packages (rc=$rc)"; tail -5 "$D/log"; fail=1
fi
got=$(cat epoch.txt 2>/dev/null || true)
if [ "$erc" != 0 ] || [ "$got" != "$EPOCH" ]; then
  echo "FAIL: a task did not see the outer SOURCE_DATE_EPOCH (rc=$erc, wrote '$got', want $EPOCH)"
  tail -5 "$D/epoch.log"; fail=1
fi
seed=$(cat seed.txt 2>/dev/null || true)
if [ "$src" != 0 ] || [ "$seed" != 0 ]; then
  echo "FAIL: a task did not see the outer PYTHONHASHSEED (rc=$src, wrote '$seed', want 0)"
  tail -5 "$D/seed.log"; fail=1
fi
echo "variables no compiler reads: plain compile $plain, behind a shell $wrapped (want 0 and 3), plain compile rc=$prc"
if [ "$plain" != 0 ] || [ "$wrapped" != 3 ] || [ "$prc" != 0 ] || [ ! -s plain.o ]; then
  echo "FAIL: what a compile carries of the environment is wrong"; tail -5 "$D/plain.log"; fail=1
fi
if [ "$fail" = 0 ]; then
  echo "PASS: the forwarded packages travel as one environment reference and the"
  echo "  generator read files from both; a task saw the outer SOURCE_DATE_EPOCH"
  echo "  and PYTHONHASHSEED."
  rm -rf "$D"; exit 0
fi
echo "  build dir kept: $D"
exit 1
