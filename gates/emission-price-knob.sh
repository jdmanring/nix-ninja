#!/usr/bin/env bash
# A TASK-BINARY MOVE PRICED UNDER THE STABLE-BUILDER KNOB, the consumer's key.
#
# `emission-price.sh` prints GLOBAL RE-KEY whenever the task drvPath moves,
# which is true of an UNKNOBBED emission: the task binary's store path is the
# builder of every plain task derivation. The consumer runs the knob
# (`NIX_NINJA_TASK_BUILDER=/nn-task/bin/nix-ninja-task`, `NIX_NINJA_TASK_ABI`,
# read off its round's drvs), where the builder is a mount path and the key
# carries the ABI instead, so a task-binary move costs the bank nothing unless
# the ABI moves. On 2026-10-11 the unknobbed verdict said every banked compile
# was spent and the consumer's compiles kept their keys; the answer existed
# only in a throwaway script. This is that script as an instrument.
#
# One `deps = gcc` compile, emitted with `-t drv` at BASE and at the working
# tree's HEAD (by revision, the consumer's form), with and without the knob.
#   CONTROL  unknobbed, the two must DIFFER, or this cannot see a task-binary
#            move at all (and a FREE below would be a dead instrument)
#   SUBJECT  knobbed, IDENTICAL means the consumer's bank keeps its keys
# Configuration A: the driver runs outside any derivation and takes the
# daemon's ordinary route. Needs python3, git and tail on PATH, and a daemon
# that accepts content-addressed derivations.
#   FREE UNDER THE KNOB    exit 0
#   MOVED UNDER THE KNOB   exit 1
#   NO ANSWER              exit 2
# Usage: emission-price-knob.sh BASE_REV [HEAD_REV]
# BASE_REV is required: the revision whose keys are banked (a consumer's pin).
# A run with no base is NO ANSWER, because no default can know which revision
# a consumer banked. Run it under the caller's nix-work lock, if it keeps one:
# a pricer beside other nix work measures the other work.
# NN_KNOB_OUTPUTS=1 also answers whether the ABI may stay: the knob keeps a
# banked key only if the new task binary WRITES the same bytes. It builds the
# unknobbed compile (a.o) and a shared-library link (libf.so, rpath patching)
# at BASE and HEAD, each under its own revision's task binary, and compares
# NAR hashes. Task outputs are floating content-addressed, and `--rebuild`
# cannot check one ("some outputs ... are not valid" even right after a
# build, measured 2026-11-15), so there is no determinism arm: two
# independent builds matching byte for byte is a positive answer, and a
# difference is reported as either a changed task or a nondeterministic
# build, never as an ABI verdict. Each side's builder is printed so the
# reader can see which task binary built it. Printed after the key verdict
# and before the exit; it does not change the exit code.
# NN_KNOB_DYNAMIC=1 also prices the DRIVER half on configuration C's dynamic
# derivations (see the block at the end), and lets a driver-only move answer.
# NN_KNOB_ABI overrides the ABI (default 1, the consumer's value). Three
# arms: CONTROL (above), SUBJECT, and SENSITIVITY (ABI 1 vs 2 at head must
# differ, or the knobbed comparison cannot see a move).
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd) || exit 2
[ -f "$REPO/Cargo.toml" ] || { echo "NO ANSWER: no nix-ninja tree above $0"; exit 2; }
b() { nice -n 10 nix build --cores 8 --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@" 2>/dev/null | tail -1; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1"; }

[ -n "${1:-}" ] || { echo "NO ANSWER: give BASE_REV, the revision whose keys are banked"; exit 2; }
BASE=$(git -C "$REPO" rev-parse --verify --quiet "$1^{commit}") || { echo "NO ANSWER: $1 is not a commit here"; exit 2; }
HEAD=$(git -C "$REPO" rev-parse "${2:-HEAD}")
git -C "$REPO" diff --quiet HEAD -- crates Cargo.toml Cargo.lock vendor-n2 \
  || echo "note: the working tree differs from HEAD; this prices HEAD as committed"

GCC=$(px gcc); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default")
for t in "$GCC" "$CU" "$BASH" "$PE" "$NIXP"; do
  [ -n "$t" ] || { echo "NO ANSWER: a tool did not resolve"; exit 2; }
done

D=$(mktemp -d -t nn-knob-XXXXXX)
trap 'rm -rf "$D"' EXIT
printf 'int f(void){return 1;}\n' > "$D/a.c"
printf 'rule cc\n  command = gcc -MD -MF $out.d -c $in -o $out\n  deps = gcc\n  depfile = $out.d\nbuild a.o: cc a.c\nrule link\n  command = gcc -shared $in -o $out\nbuild libf.so: link a.o\n' > "$D/build.ninja"

# emit <rev> <knob|plain> [abi] [target]: the emitted drv path, or nothing
emit() {
  local nn task
  nn=$(b "git+file://$REPO?rev=$1#nix-ninja"); task=$(b "git+file://$REPO?rev=$1#nix-ninja-task")
  [ -n "$nn" ] && [ -n "$task" ] || return 0
  rm -f "$D/.nix-ninja-resolve-cache.v1"
  local knob=()
  [ "$2" = knob ] && knob=(NIX_NINJA_TASK_BUILDER=/nn-task/bin/nix-ninja-task "NIX_NINJA_TASK_ABI=${3:-${NN_KNOB_ABI:-1}}")
  ( cd "$D" && env -i HOME="$HOME" PATH="$nn/bin:$task/bin:$NIXP/bin:$GCC/bin:$BASH/bin:$CU/bin:$PE/bin" \
      "${knob[@]}" NIX_NINJA_TASK="$task/bin/nix-ninja-task" NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
      NIX_CONFIG="experimental-features = $F" "$nn/bin/nix-ninja" -t drv "${4:-a.o}" 2>/dev/null ) \
    | python3 -c 'import json,sys
try: print(next(iter(json.load(sys.stdin))))
except Exception: pass'
}

c0=$(emit "$BASE" plain); c1=$(emit "$HEAD" plain)
k0=$(emit "$BASE" knob);  k1=$(emit "$HEAD" knob)
# SENSITIVITY: the knobbed arm must be able to MOVE, or a FREE from it is the
# shape every fake pass in this corpus has had. A different ABI on one side
# of the same revision is the move the knob exists to carry.
s0=$(emit "$HEAD" knob 1); s1=$(emit "$HEAD" knob 2)
echo "base $BASE"
echo "head $HEAD"
echo "control (no knob): ${c0:-EMPTY} -> ${c1:-EMPTY}"
echo "subject (knob)   : ${k0:-EMPTY} -> ${k1:-EMPTY}"
echo "sensitivity (ABI 1 vs 2 at head): ${s0:-EMPTY} -> ${s1:-EMPTY}"
for v in "$c0" "$c1" "$k0" "$k1" "$s0" "$s1"; do
  [ -n "$v" ] || { echo "NO ANSWER: an emission was empty"; exit 2; }
done
if [ "$c0" = "$c1" ] && [ -n "${NN_KNOB_DYNAMIC:-}" ]; then
  # A driver-only move: the task half has nothing to price, the driver half
  # below does. Its verdict alone decides the exit.
  echo "task half: not exercised (the task binary did not move between these revisions)"
  TASK_SKIPPED=1; rc=0
elif [ "$c0" = "$c1" ]; then
  echo "NO ANSWER: the control did not move, so this cannot see a task-binary move (did the task binary change between these revisions?)"
  exit 2
fi
if [ "$s0" = "$s1" ]; then
  echo "NO ANSWER: an ABI change did not move the knobbed emission, so a FREE here would mean nothing"
  exit 2
fi
if [ -n "${TASK_SKIPPED:-}" ]; then
  verdict="task half: no verdict"
elif [ "$k0" = "$k1" ]; then
  verdict="FREE UNDER THE KNOB: the consumer's banked compiles keep their keys; only the /nn-task mount moves"; rc=0
else
  verdict="MOVED UNDER THE KNOB: the consumer's banked compiles re-key"; rc=1
fi
echo "$verdict"
if [ -n "${NN_KNOB_OUTPUTS:-}" ]; then
  nar() { nix path-info --extra-experimental-features "$F" --json "$1" 2>/dev/null \
            | python3 -c 'import json,sys
d=json.load(sys.stdin); v=d[next(iter(d))] if isinstance(d,dict) else d[0]; print(v["narHash"])' 2>/dev/null; }
  same=0
  for t in a.o libf.so; do
    d0=$(emit "$BASE" plain "" "$t"); d1=$(emit "$HEAD" plain "" "$t")
    # Every output, not the last printed: a compile has two (the object and
    # its depfile), and `b` keeps one line.
    allout() { nice -n 10 nix build --cores 8 --extra-experimental-features "$F" \
                 --no-link --print-out-paths "$1^*" 2>/dev/null | sort; }
    nars() { local p; for p in $1; do h=$(nar "$p"); printf '%s=%s ' "${p#*-ninja-build-}" "${h:-NOHASH}"; done; }
    o0=$(allout "$d0"); o1=$(allout "$d1")
    for d in "$d0" "$d1"; do
      echo "outputs $t: builder of ${d:-EMPTY}: $(nix derivation show --extra-experimental-features "$F" "$d" 2>/dev/null \
        | python3 -c 'import json,sys
d=json.load(sys.stdin); d=d.get("derivations",d); print(next(iter(d.values()))["builder"])' 2>/dev/null)"
    done
    h0=$(nars "$o0"); h1=$(nars "$o1")
    echo "outputs $t: base ${d0:-EMPTY} -> ${h0:-NOHASH}"
    echo "outputs $t: head ${d1:-EMPTY} -> ${h1:-NOHASH}"
    [ -n "$o0" ] && [ -n "$o1" ] && [[ "$h0$h1" != *NOHASH* ]] \
      || { echo "OUTPUTS: NO ANSWER: $t did not build, or an output had no hash, at a revision"; exit 2; }
    [[ "$h0" == *"$t="* ]] || { echo "OUTPUTS: NO ANSWER: no output named $t among: $h0"; exit 2; }
    [ "$d0" != "$d1" ] || { echo "OUTPUTS: NO ANSWER: $t's two emissions are one derivation, so one task binary built both"; exit 2; }
    [ "$h0" = "$h1" ] && same=$((same + 1))
  done
  if [ "$same" = 2 ]; then
    echo "OUTPUTS IDENTICAL: both task binaries write the same bytes for a compile and a link; the ABI may stay"
  else
    echo "OUTPUTS DIFFER ($same of 2 identical): either the task binary changed what a task writes (the ABI must move) or the build is not reproducible; determinism is NOT established here"
  fi
fi
# NN_KNOB_DYNAMIC=1 ALSO PRICES THE DRIVER HALF. In DRV mode (configuration C)
# a compile with a generated input is emitted as a DYNAMIC derivation whose
# builder is the DRIVER (`build_dynamic_task_derivation`), so a driver move
# re-keys it unknobbed and `NIX_NINJA_DRIVER_BUILDER` is what keeps it. Same
# three arms as above, on that derivation. A FAKE PASS here is reading the
# PLAIN derivation, which never names the driver and so reads FREE across any
# driver move; the knobbed emission's builder must therefore be the stable
# driver path, or the arm is NO ANSWER.
if [ -n "${NN_KNOB_DYNAMIC:-}" ]; then
  Y=$D/dyn; mkdir -p "$Y"
  printf '#include "gen.h"\nint g(void){return G;}\n' > "$Y/d.c"
  printf 'rule gen\n  command = printf "#define G 1\\n" > $out\nbuild gen.h: gen\nrule cc\n  command = gcc -MD -MF $out.d -c $in -o $out\n  deps = gcc\n  depfile = $out.d\nbuild d.o: cc d.c | gen.h\n' > "$Y/build.ninja"
  # The output-derivation route reads $src (the package source that
  # mkMesonPackage passes) and keys the dynamic derivation on it; unset, every
  # emission fails "Expected $src to be set". One content-addressed copy of
  # the fixture's source, shared by all six emissions.
  mkdir -p "$D/dynsrc" && cp "$Y/d.c" "$D/dynsrc/"
  SRC=$(nix store add-path --name nn-knob-dyn-src "$D/dynsrc" 2>/dev/null)
  [ -n "$SRC" ] || { echo "DYNAMIC: NO ANSWER: the fixture source did not reach the store"; exit 2; }
  # emit_dyn <rev> <knob|plain> [abi]: "<drv path> <builder>", or nothing
  emit_dyn() {
    local nn task knob=()
    nn=$(b "git+file://$REPO?rev=$1#nix-ninja"); task=$(b "git+file://$REPO?rev=$1#nix-ninja-task")
    [ -n "$nn" ] && [ -n "$task" ] || return 0
    rm -f "$Y/.nix-ninja-resolve-cache.v1"
    [ "$2" = knob ] && knob=(NIX_NINJA_TASK_BUILDER=/nn-task/bin/nix-ninja-task
      NIX_NINJA_DRIVER_BUILDER=/nn-driver/bin/nix-ninja "NIX_NINJA_TASK_ABI=${3:-${NN_KNOB_ABI:-1}}")
    ( cd "$Y" && env -i src="$SRC" HOME="$HOME" PATH="$nn/bin:$task/bin:$NIXP/bin:$GCC/bin:$BASH/bin:$CU/bin:$PE/bin" \
        "${knob[@]}" NIX_NINJA_DRV=true NIX_NINJA_TASK="$task/bin/nix-ninja-task" NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
        NIX_CONFIG="experimental-features = $F" "$nn/bin/nix-ninja" -t drv d.o 2>/dev/null ) \
      | python3 -c 'import json,sys
try:
    d=json.load(sys.stdin); k=next(iter(d)); print(k, d[k]["builder"])
except Exception: pass'
  }
  dc0=$(emit_dyn "$BASE" plain); dc1=$(emit_dyn "$HEAD" plain)
  dk0=$(emit_dyn "$BASE" knob);  dk1=$(emit_dyn "$HEAD" knob)
  ds0=$(emit_dyn "$HEAD" knob 1); ds1=$(emit_dyn "$HEAD" knob 2)
  echo "dynamic control (no knob): ${dc0:-EMPTY} -> ${dc1:-EMPTY}"
  echo "dynamic subject (knob)   : ${dk0:-EMPTY} -> ${dk1:-EMPTY}"
  echo "dynamic sensitivity (ABI): ${ds0:-EMPTY} -> ${ds1:-EMPTY}"
  for v in "$dc0" "$dc1" "$dk0" "$dk1" "$ds0" "$ds1"; do
    [ -n "$v" ] || { echo "DYNAMIC: NO ANSWER: an emission was empty"; exit 2; }
  done
  # Every knobbed emission, subject pair and sensitivity pair: a driver that
  # ignores the knob emits a store-path builder, so a base revision before the
  # knob would read MOVED for that reason alone.
  for v in "$dk0" "$dk1" "$ds0" "$ds1"; do
    [ "${v#* }" = /nn-driver/bin/nix-ninja ] \
      || { echo "DYNAMIC: NO ANSWER: a knobbed emission's builder is ${v#* }, not the stable driver (a revision before the driver knob, or not the dynamic derivation)"; exit 2; }
  done
  # The control's premise is that the DRIVER moved: read it, do not infer it.
  drv_re='^/nix/store/[^/]+/bin/nix-ninja$'
  [[ "${dc0#* }" =~ $drv_re && "${dc1#* }" =~ $drv_re && "${dc0#* }" != "${dc1#* }" ]] \
    || { echo "DYNAMIC: NO ANSWER: the unknobbed builders (${dc0#* }, ${dc1#* }) are not two different driver store paths"; exit 2; }
  [ "${dc0%% *}" != "${dc1%% *}" ] \
    || { echo "DYNAMIC: NO ANSWER: the unknobbed dynamic derivation did not move (did the driver change between these revisions?)"; exit 2; }
  [ "${ds0%% *}" != "${ds1%% *}" ] \
    || { echo "DYNAMIC: NO ANSWER: an ABI change did not move the knobbed dynamic derivation"; exit 2; }
  # rc still holds the task half's verdict: this half can add a move, never clear one.
  if [ "${dk0%% *}" = "${dk1%% *}" ]; then
    echo "DYNAMIC: FREE UNDER THE KNOB: a driver move keeps the dynamic derivations' keys"
  else
    echo "DYNAMIC: MOVED UNDER THE KNOB: the dynamic derivations re-key"; rc=1
  fi
fi
exit "$rc"
