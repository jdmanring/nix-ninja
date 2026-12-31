#!/usr/bin/env bash
# What a compile's own text and flags are asked reaches its derivation.
#
# Three answers are found once and used elsewhere, and no unit test sees the
# use: dropping any leaves every driver test green.
#
#   climbs  the directories a `..` in a source's include spelling enters
#           (openblas: `kernel/x86_64/../generic/impl.c`). A task creates them
#           from NIX_NINJA_MKDIRS. The include walk names them.
#   again   a compile whose depfile an earlier run left in the build directory
#           comes out as it did without one. 0.2.0-dev.187 read that list in place of
#           the scan, and the second run of an unchanged project outside a build
#           made every compile anew.
#   raw     whether a forwarded wrapper variable defines a macro to one of the
#           outer derivation's own output paths (nss: `-DNIX_NSS_LIBDIR`). Such
#           a step is given the real path; any other the stand-in.
#   scans   what an earlier driver of the build found in a header
#           (`kept_scans`), taken while the header has its size and time. One
#           edited since is read again.
#
# The directory a climb enters is inside the build directory and holds no file:
# outside it, or with an input beneath it, something else supplies it.
#
# Seconds and no sandbox: `-t drv` resolves rather than builds. Configuration
# A, blanket off. NN_COMPILE_DRIVER names a store directory holding
# `bin/nix-ninja`, to run a driver cargo built (a mutant).
#
#   PASS       the climb is emitted from the walk, a plain source emits none;
#              an earlier run's depfile changes nothing; the define keeps the real path and an
#              include directory in the same variable does not; the second
#              drive takes the headers' scans from the first and emits the
#              same, and the third sees what an edited header includes
#   FAIL       any of these differs
#   NO ANSWER  (exit 2) a drive failed or emitted no single derivation
set -u

FEAT='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
b() { nice -n 10 nix build --cores 8 --extra-experimental-features "$FEAT" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

SRC=${NN_GATE_SRC:-$REPO}
NN=${NN_COMPILE_DRIVER:-$(b "$SRC#nix-ninja")} && [ -x "$NN/bin/nix-ninja" ] || { echo "NO ANSWER: the driver did not build"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the task binary did not build"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); CC=$(px gcc)
# The flake's own nix input, never whichever nix the store lists first.
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)
for t in "$CU" "$BASH" "$PE" "$CC" "$NIXP"; do
  [ -n "$t" ] || { echo "NO ANSWER: a tool did not resolve"; exit 2; }
done

D=$(mktemp -d -t nn-compile-answers-XXXXXX)
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$D"' EXIT
D=$(realpath "$D")
mkdir -p "$D/src" "$D/build/kern/x86" "$D/build/kern/generic"
printf 'int impl(void){return 0;}\n' > "$D/build/kern/generic/impl.c"
printf '#include "%s/build/kern/x86/../generic/impl.c"\n' "$D" > "$D/src/climb.c"
printf 'int plain(void){return 0;}\n' > "$D/src/plain.c"
cat > "$D/build/build.ninja" <<NINJA
rule cc
  command = gcc -MD -MQ \$out -MF \$out.d -o \$out -c \$in
  deps = gcc
  depfile = \$out.d
build climb.o: cc $D/src/climb.c
build plain.o: cc $D/src/plain.c
NINJA
OUT=/nix/store/00000000000000000000000000000000-outer-1.0

# drive <name> <target> [VAR=VALUE...]; status is the driver's
drive() {
  local name=$1 target=$2; shift 2
  ( cd "$D/build" && env "$@" \
    PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 NIX_NINJA_DEBUG_DISCOVERY=1 \
    "$NN/bin/nix-ninja" -t drv "$target" > "$D/$name.json" 2> "$D/$name.err"
  ) || { echo "NO ANSWER: the $name drive exited non-zero"; tail -3 "$D/$name.err"; exit 2; }
}

# env_of <name> <variable>: its value in the one derivation the drive emitted
env_of() {
  python3 - "$D/$1.json" "$2" <<'PY' || { echo "NO ANSWER: the $1 drive emitted no single derivation" >&2; kill $$; }
import json, sys
(e,) = json.load(open(sys.argv[1])).values()
print(e["env"].get(sys.argv[2], ""))
PY
}

fails=0
want() { # <what> <got> <wanted>
  echo "$1: ${2:-(none)}"
  [ "$2" = "$3" ] || { echo "FAIL: $1 should be ${3:-(none)}"; fails=1; }
}

drive walk climb.o
drive plain plain.o
want "climbs, from the walk" "$(env_of walk NIX_NINJA_MKDIRS)" kern/x86
want "climbs, of a source with none" "$(env_of plain NIX_NINJA_MKDIRS)" ""

printf 'climb.o: %s/src/climb.c %s/build/kern/generic/impl.c\n' "$D" "$D" > "$D/build/climb.o.d"
drive again climb.o
cmp -s "$D/walk.json" "$D/again.json" && same=yes || same=no
want "the same derivation beside an earlier run's depfile" "$same" yes

names() { case $(env_of "$1" NIX_CFLAGS_COMPILE) in *"$OUT"*) echo real ;; *-outer-1.0*) echo stand-in ;; *) echo neither ;; esac; }
drive define plain.o out="$OUT" NIX_CFLAGS_COMPILE="-DLIBDIR=\"$OUT/lib\""
drive incdir plain.o out="$OUT" NIX_CFLAGS_COMPILE="-I$OUT/include"
want "outer path in a define" "$(names define)" real
want "outer path in an include directory" "$(names incdir)" stand-in

# Twelve headers, for the first eight are read whatever is kept. Dated an hour
# back: what was changed this moment is not kept.
mkdir -p "$D/top"
for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
  printf '#pragma once\n' > "$D/src/h$i.h"; echo "#include \"h$i.h\"" >> "$D/src/many.c"
done
printf '#pragma once\n' > "$D/src/late.h"
touch -d '1 hour ago' "$D"/src/*.h
printf 'build many.o: cc %s/src/many.c\n' "$D" >> "$D/build/build.ninja"
scans() { sed -n 's/.*, \([0-9]*\) headers as an earlier driver scanned them.*/\1/p' "$D/$1.err" | tail -1; }
carries() { case $(env_of "$1" NIX_NINJA_INPUTS) in *late.h*) echo yes ;; *) echo no ;; esac; }
for run in first second edited; do
  [ $run != edited ] || printf '#include "late.h"\n' > "$D/src/h12.h"
  drive $run many.o NIX_BUILD_TOP="$D/top" NIX_NINJA_RPC_HOST_ROUTE=1
done
want "scans taken, by the first drive" "$(scans first)" 0
want "scans taken, by the second" "$(scans second)" 4
want "scans taken, with one header edited" "$(scans edited)" 3
want "the same derivation from kept scans" "$(cmp "$D/first.json" "$D/second.json" && echo yes)" yes
want "a new include, before the edit" "$(carries second)" no
want "a new include, after it" "$(carries edited)" yes

[ $fails = 0 ] || exit 1
echo "PASS: a compile's climbs and its wrapper's defines reach its derivation"
