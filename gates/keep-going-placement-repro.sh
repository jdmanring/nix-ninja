#!/usr/bin/env bash
# ONE FAILED OUTPUT MUST NOT COST THE OTHERS. With NIX_NINJA_KEEP_GOING=1 a
# batch realise that fails is repeated output by output: the failed one is
# named, every other one is placed, and the run exits non-zero. Placement
# pairs two lists by position, so one entry dropped from one of them would
# put a file's contents under its neighbor's name. The failing output is
# therefore requested between good ones, each good file holds its own name,
# and one is a link whose target nobody requests, which is placed in a second
# round over the shortened lists.
#
# The control is the same graph without the variable: it must place nothing,
# or the subject proves nothing about the variable. (A log line cannot tell:
# a step that fails as it is built is named either way.)
#
# The driver must also record what the failed run placed. The next pass in the
# same tree sets those files aside; without the record it reads them as files
# configure left. The unplaced ones must not be in it, and no ninja log may be
# written, where a failed step's older output would read as built.
#
# Both orders of building are driven: by default a step fails when it is
# built, and with NIX_NINJA_REALISE_AT_TASK=0 inside the placement batch. The
# last drive names a phony target holding the failed step and a step that
# needs it: neither may be placed, and the good files still are.
#
# A step the driver runs in the build directory (here a stand-in `cargo build`)
# has its inputs placed by the same function. With a good input it must run;
# with the failed one it must not start, or it reads a file that is not there.
# Which of two such steps the driver starts first is not fixed, and one whose
# input failed must not stop the other in either order. The last drive fixes
# the order: its good step waits for another step run in the build directory,
# so the step whose input failed is started before it, and it waits until the
# driver's log names that failure or the end of the run, so it is still
# running when the failure is handled whatever the machine's speed.
# Configuration A. Needs a builder-rpc-v0 daemon. Run from a
# checkout.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CORES=${NN_GATE_CORES:-8}
b() { nice -n 10 nix build --cores "$CORES" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
NN=$(b "$REPO#nix-ninja"); TASK=$(b "$REPO#nix-ninja-task")
CC=$(px gcc); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

D=$(mktemp -d -t nn-keepgoing-XXXXXX)
mkdir "$D/bin"
cat > "$D/bin/cargo" <<EOF
#!$BASH/bin/bash
case \$2 in here-late*)
  for _ in {1..300}; do
    log=\$(< "$D/late.log")
    [[ \$log == *"FAILED here-bad"* || \$log == *ABORTED* ]] && break
    sleep 0.1
  done ;;
esac
echo "\$2" > "\$2"
EOF
chmod +x "$D/bin/cargo"
N=${D##*/}  # a word, not a path: the driver respells paths near the build dir
drive() { # drive <dir> [VAR=value ...]
  local dir=$D/$1; shift
  mkdir -p "$dir"
  # The nonce keeps an earlier run's outputs from answering for this one.
  cat > "$dir/build.ninja" <<EOF
rule put
  command = echo $N \$out > \$out
rule link
  command = echo $N real.txt > real.txt && ln -s real.txt link.txt
rule bad
  command = echo $N && exit 3
build a.txt: put
build bad.txt: bad
build link.txt | real.txt: link
build z.txt: put
build after.txt: put bad.txt
rule here
  command = cargo build \$out
build here-good.txt: here z.txt
build here-bad.txt: here bad.txt
build here-first.txt: here z.txt
build here-late.txt: here here-first.txt
build every: phony a.txt bad.txt after.txt link.txt z.txt
EOF
  local rc=0
  (cd "$dir" && env -i HOME="$D" PATH="$D/bin:$NN/bin:$CC/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $F" "$@" \
    "$NN/bin/nix-ninja" ${TARGETS:-a.txt bad.txt link.txt z.txt}) > "$dir.log" 2>&1 || rc=$?
  echo "$rc"
}
fail() { echo "FAIL: $1"; tail -n 8 "$2"; echo "  kept: $D"; exit 1; }

# placed <dir>: the good files, each under its own name, and no other
placed() {
  local dir=$1 log=$D/$1.log f
  for f in bad.txt after.txt; do
    [ ! -e "$D/$dir/$f" ] || fail "$dir: $f was placed" "$log"
  done
  for f in a.txt real.txt z.txt; do
    [ "$(cat "$D/$dir/$f" 2>/dev/null)" = "$N $f" ] || fail "$dir: $f is missing or holds another file's contents" "$log"
  done
  [ "$(readlink "$D/$dir/link.txt")" = real.txt ] || fail "$dir: link.txt does not name real.txt" "$log"
  local rec; rec=$(find "$D/$dir" -name placed.v1)
  [ -n "$rec" ] || fail "$dir: the run left no record of what it placed" "$log"
  for f in a.txt real.txt link.txt z.txt; do
    grep -qE "^F .* $f\$" "$rec" || fail "$dir: $f was placed and is not recorded" "$rec"
  done
  ! grep -qE ' (bad|after)\.txt$' "$rec" || fail "$dir: a file that was not placed is recorded" "$rec"
  [ ! -e "$D/$dir/.ninja_log" ] || fail "$dir: a failed run wrote .ninja_log" "$log"
}
# named <dir>: bad.txt is named as failed, and nothing else is
named() {
  local log=$D/$1.log
  [ "$(grep -oE 'nix-ninja: FAILED [^ :]+' "$log" | sort -u)" = 'nix-ninja: FAILED bad.txt' ] \
    || fail "$1: the failed output is not the one named, or not the only one" "$log"
}

for mode in 1 0; do
  m=NIX_NINJA_REALISE_AT_TASK=$mode
  rc=$(drive control$mode $m); log=$D/control$mode.log
  [ "$rc" != 0 ] || fail "control: a graph with a failing edge exited 0" "$log"
  [ ! -e "$D/control$mode/a.txt" ] || fail "control: the run without the variable already keeps going" "$log"
  rc=$(drive subject$mode $m NIX_NINJA_KEEP_GOING=1)
  [ "$rc" != 0 ] || fail "a run with a failed output exited 0" "$D/subject$mode.log"
  named subject$mode; placed subject$mode
done
rc=$(TARGETS=every drive phony NIX_NINJA_KEEP_GOING=1)
[ "$rc" != 0 ] || fail "a phony target with a failed member exited 0" "$D/phony.log"
named phony; placed phony
for mode in 1 0; do
  rc=$(TARGETS="here-good.txt here-bad.txt" drive here$mode NIX_NINJA_REALISE_AT_TASK=$mode NIX_NINJA_KEEP_GOING=1)
  log=$D/here$mode.log
  [ "$rc" != 0 ] || fail "here$mode: a step whose input failed exited 0" "$log"
  grep -q '^nix-ninja: ran local edge here-good.txt ' "$log" && [ -e "$D/here$mode/here-good.txt" ] || fail "here$mode: the step with a good input did not run in the build directory" "$log"
  [ ! -e "$D/here$mode/here-bad.txt" ] || fail "here$mode: a step ran although its input could not be built" "$log"
done
rc=$(TARGETS="here-late.txt here-bad.txt" drive late NIX_NINJA_REALISE_AT_TASK=0 NIX_NINJA_KEEP_GOING=1)
log=$D/late.log
[ "$rc" != 0 ] || fail "late: a step whose input failed exited 0" "$log"
[ "$(grep -o 'running local edge here-[a-z]*' "$log" | grep -v first | head -1)" = 'running local edge here-bad' ] \
  || { echo "NO ANSWER: the step whose input fails was not started before the late one, so the order under test was not driven"; tail -n 8 "$log"; echo "  kept: $D"; exit 2; }
grep -q '^nix-ninja: ran local edge here-late.txt ' "$log" && [ -e "$D/late/here-late.txt" ] || fail "late: a step whose input failed stopped a step started after it" "$log"
[ ! -e "$D/late/here-bad.txt" ] || fail "late: a step ran although its input could not be built" "$log"
echo "PASS: one failed output is named and the others are placed under their own names"
rm -rf -- "$D"
