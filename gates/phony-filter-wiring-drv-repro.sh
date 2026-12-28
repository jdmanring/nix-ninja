#!/usr/bin/env bash
# The arms assign their result variables through eval, which shellcheck cannot
# follow.
# shellcheck disable=SC2154
# the phony filter is called where a compile's inputs are collected.
#
# `compile_filter_drops` decides, per file a phony expansion reaches, whether a
# compile carries it: a generated object or source is dropped (perfetto's
# `.gen.o` world), generated data is kept (libid3tag `genre.dat`, openal-soft
# `default_hrtf.txt`, fixed in `3b2efcc`). Its unit arms pin the function, and
# NONE pins the call: replacing `if compile_filter_drops(` with `if false &&`
# leaves all 670 driver tests green (2026-11-16). This gate reads the emission.
#
# The fixture's translation unit names neither generated file, so the
# `named_by_tu` guard cannot answer and only the shape guard decides.
#
# Seconds and no sandbox: `-t drv` resolves rather than builds. Configuration
# A. Blanket off (NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0), so only the phony
# expansion can carry the files.
#
# A second compile pins what the first cannot: which inputs a step declares
# itself, and that the answer is that step's alone. `y.c.o` orders after
# `x.c.o`, so both are prepared in one run; it declares the generated source
# `moc.c`, which the phony lists too, and `moc.c` must survive (bluez-qt), while
# `gen.dat`, met first by `x.c.o`, must not be taken as already seen.
#
# NN_PHONY_DRIVER names a store or build directory holding `bin/nix-ninja`, to
# run a driver cargo built (a mutant) without a Nix build of it. Its verdict is
# worded apart, so one left in the environment fails a corpus run.
#
# The control is `3b2efcc^` (`NN_PHONY_CONTROL_REV`), the header-allowlist
# filter: it must drop the `.dat`, or the fixture does not model the class.
#   PASS       head carries gen.dat and not gen.o in both compiles, and moc.c
#              where it is declared; the control drops gen.dat
#   FAIL       head drops gen.dat (the class) or carries gen.o (the call is
#              bypassed), drops the declared moc.c, or the control already
#              carries gen.dat
#   NO ANSWER  (exit 2) a drive failed or emitted no single derivation
set -u

FEAT='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
b() { nice -n 10 nix build --cores 8 --extra-experimental-features "$FEAT" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

CTL_REV=$(git -C "$REPO" rev-parse "${NN_PHONY_CONTROL_REV:-3b2efcc^}") || exit 2
SRC=${NN_GATE_SRC:-$REPO}
NN=${NN_PHONY_DRIVER:-$(b "$SRC#nix-ninja")} && [ -x "$NN/bin/nix-ninja" ] || { echo "NO ANSWER: the driver did not build"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the task binary did not build"; exit 2; }
CTL_NN=$(b "git+file://$REPO?rev=$CTL_REV#nix-ninja") || { echo "NO ANSWER: the control driver did not build"; exit 2; }
CTL_TASK=$(b "git+file://$REPO?rev=$CTL_REV#nix-ninja-task") || { echo "NO ANSWER: the control task binary did not build"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); CC=$(px gcc)
# The flake's own nix input, never whichever nix the store lists first.
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)
for t in "$CU" "$BASH" "$PE" "$CC" "$NIXP"; do
  [ -n "$t" ] || { echo "NO ANSWER: a tool did not resolve"; exit 2; }
done

D=$(mktemp -d -t nn-phonyfilter-XXXXXX)
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$D"' EXIT
mkdir -p "$D/src" "$D/build"
printf 'int x(void){return 0;}\n' > "$D/src/x.c"
printf 'int y(void){return 0;}\n' > "$D/src/y.c"
printf 'seed\n' > "$D/src/seed"
cat > "$D/build/build.ninja" <<'NINJA'
rule gen
  command = cp $in $out
rule cc
  command = gcc -MD -MQ $out -MF $out.d -o $out -c $in
  deps = gcc
  depfile = $out.d
build gen.dat: gen ../src/seed
build gen.o: gen ../src/seed
build moc.c: gen ../src/seed
build cmake_object_order_depends_target_x: phony gen.dat gen.o moc.c
build x.c.o: cc ../src/x.c || cmake_object_order_depends_target_x
build y.c.o: cc ../src/y.c | moc.c || x.c.o cmake_object_order_depends_target_x
NINJA

# drive <driver> <taskbin> <json out> <target>; status is the driver's
drive() {
  ( cd "$D/build" || exit 2
    PATH="$1/bin:$2/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin" \
    NIX_NINJA_TASK="$2/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
    "$1/bin/nix-ninja" -t drv "$4" > "$3" 2>"$3.err"
  )
}

# read_drv <json>: "D<dat>O<obj>M<moc>" from the input tokens' build paths
# (`<path>:<build path>:<rel>`); nothing if unparseable
read_drv() {
  python3 - "$1" <<'PY'
import json, sys
try:
    j = json.load(open(sys.argv[1]))
    (e,) = j.values()
    toks = e["env"].get("NIX_NINJA_INPUTS", "").split()
except Exception:
    sys.exit(0)
built = {t.split(":")[1] for t in toks if t.count(":") >= 2}
print(f"D{int('gen.dat' in built)}O{int('gen.o' in built)}M{int('moc.c' in built)}")
PY
}

for arm in head_x head_y ctl_x; do
  case $arm in
    head_*) dn=$NN; dt=$TASK ;;
    *) dn=$CTL_NN; dt=$CTL_TASK ;;
  esac
  drive "$dn" "$dt" "$D/$arm.json" "${arm#*_}.c.o" || {
    echo "NO ANSWER: the $arm drive exited non-zero"; tail -3 "$D/$arm.json.err"; exit 2; }
  r=$(read_drv "$D/$arm.json")
  [ -n "$r" ] || { echo "NO ANSWER: the $arm drive emitted no single derivation"; exit 2; }
  eval "${arm}_r='$r'"
done

echo "head  x.c.o $head_x_r  y.c.o $head_y_r"
echo "ctl   x.c.o $ctl_x_r  ($CTL_REV)"
fails=0
[[ $ctl_x_r = D0O0* ]] || { echo "FAIL: the control must drop both generated files, or the fixture does not model the class"; fails=1; }
case $head_x_r in
  D1O0M0) ;;
  D0*) echo "FAIL: head drops gen.dat, the data a compile reads (the class)"; fails=1 ;;
  *) echo "FAIL: head carries gen.o or moc.c, so the filter is not applied where the compile's inputs are collected"; fails=1 ;;
esac
case $head_y_r in
  D1O0M1) ;;
  D0*) echo "FAIL: the second compile drops gen.dat, which the first one met"; fails=1 ;;
  *M0) echo "FAIL: the second compile drops moc.c, which it declares itself"; fails=1 ;;
  *) echo "FAIL: the second compile carries gen.o"; fails=1 ;;
esac
[ $fails = 0 ] || exit 1
[ -z "${NN_PHONY_DRIVER:-}" ] || { echo "PASS OF NN_PHONY_DRIVER ONLY: $NN"; exit 0; }
echo "PASS: the phony filter keeps generated data and drops a generated object at the call site"
