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
# The control is the same graph without the variable: it must place nothing
# and name no failed output, or the subject proves nothing about the
# variable. Configuration A. Needs a builder-rpc-v0 daemon. Run from a
# checkout.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CORES=${NN_GATE_CORES:-8}
b() { nice -n 10 nix build --cores "$CORES" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { b --impure --expr "let f = builtins.getFlake \"$REPO\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
NN=$(b "$REPO#nix-ninja"); TASK=$(b "$REPO#nix-ninja-task")
CC=$(px gcc); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
NIXP=$(b --impure --expr "(builtins.getFlake \"$REPO\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

D=$(mktemp -d -t nn-keepgoing-XXXXXX)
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
EOF
  local rc=0
  (cd "$dir" && env -i HOME="$D" PATH="$NN/bin:$CC/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $F" "$@" \
    "$NN/bin/nix-ninja" a.txt bad.txt link.txt z.txt) > "$dir.log" 2>&1 || rc=$?
  echo "$rc"
}
fail() { echo "FAIL: $1"; tail -n 8 "$2"; echo "  kept: $D"; exit 1; }

rc=$(drive control); log=$D/control.log
[ "$rc" != 0 ] || fail "control: a graph with a failing edge exited 0" "$log"
[ ! -e "$D/control/a.txt" ] && ! grep -q 'FAILED bad.txt' "$log" \
  || fail "control: the run without the variable already keeps going" "$log"

rc=$(drive subject NIX_NINJA_KEEP_GOING=1); log=$D/subject.log
[ "$rc" != 0 ] || fail "a run with a failed output exited 0" "$log"
[ "$(grep -c 'nix-ninja: FAILED ' "$log")" = 1 ] && grep -q 'nix-ninja: FAILED bad.txt' "$log" \
  || fail "the failed output is not the one named, or not the only one" "$log"
[ ! -e "$D/subject/bad.txt" ] || fail "the failed output was placed" "$log"
for f in a.txt real.txt z.txt; do
  [ "$(cat "$D/subject/$f" 2>/dev/null)" = "$N $f" ] || fail "$f is missing or holds another file's contents" "$log"
done
[ "$(readlink "$D/subject/link.txt")" = real.txt ] || fail "link.txt does not name real.txt" "$log"
echo "PASS: one failed output is named and the others are placed under their own names"
rm -rf -- "$D"
