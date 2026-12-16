#!/usr/bin/env bash
# Price the bookkeeping filter on the implicit-input blanket against a REAL
# CMake configure, which no emission-price shape carries: emission-price.sh
# runs every shape with NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 (blanket off), and
# emission-price-b.sh's fixtures are hand-written ninja with no CMake files.
#
# Usage:  bookkeeping-blanket-price.sh BASE_REV [HEAD_TREE]
#   BASE_REV   revision of this repository (the consumer's pin, normally)
#   HEAD_TREE  checkout to price; default: the tree this script lives in
# Run under local/with-nix-lock, beside no other nix work.
#
# Answers, each from emitted derivation JSON (`nix-ninja -t drv`):
#   1. link inputs: base vs head, the set difference by input name
#   2. what moves each link, one cause per arm, ALL IN ONE DIRECTORY except
#      the last (the build path is in five bookkeeping files, so comparing
#      two directories confounds every other cause with it):
#      2a  configure re-run with identical values
#      2b  configure re-run with a cache variable no compile or link reads
#          changed
#      2c  identical values configured in a different directory
#   3. a compile edge is byte identical base vs head (blanket is gated off
#      for compiles)
# Controls, run before any answer prints:
#   determinism  one driver, one tree, two emissions: identical
#   sensitivity  a changed link flag, in the same directory, moves the HEAD
#                link emission
# Exit: 0 answered, 2 NO ANSWER.
set -uo pipefail
say() { printf '%s\n' "$*"; }
die() { say "NO ANSWER: $*"; exit 2; }

BASE_REV=${1:?usage: bookkeeping-blanket-price.sh BASE_REV [HEAD_TREE]}
GATES=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# The tree this script lives in: walk up to Cargo.toml, so the published copy
# (gates/) and the private symlink (local/gates/) both find the repository root.
HEAD_TREE=${2:-$(cd "$GATES" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)}
[ -f "$HEAD_TREE/Cargo.toml" ] || die "head tree $HEAD_TREE has no Cargo.toml"
REPO=$(git -C "$HEAD_TREE" rev-parse --path-format=absolute --git-common-dir)/..
REPO=$(cd "$REPO" && pwd)
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
: "${TMPDIR:=/tmp}"
D=$(mktemp -d "$TMPDIR/nn-bkprice.XXXXXX") || die "no scratch dir"
WT=$D/base-tree
cleanup() { git -C "$REPO" worktree remove --force "$WT" 2>/dev/null; rm -rf "$D"; }
trap cleanup EXIT

nb() { nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@" 2>>"$D/nix-build.err"; }
git -C "$REPO" worktree add --detach --quiet "$WT" "$BASE_REV" || die "cannot check out $BASE_REV"
say "base   $(git -C "$WT" rev-parse --short HEAD)"
say "head   tree at $HEAD_TREE ($(git -C "$HEAD_TREE" rev-parse --short HEAD)$(git -C "$HEAD_TREE" diff --quiet HEAD -- . ':!local' || echo ' +modified'))"

DRV_BASE=$(nb "$WT#nix-ninja" | tail -1)
DRV_HEAD=$(nb "$HEAD_TREE#nix-ninja" | tail -1)
TASK=$(nb "$HEAD_TREE#nix-ninja-task" | tail -1)
px() { nb --impure --expr "let f=builtins.getFlake \"git+file://$HEAD_TREE\"; p=f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
CC=$(px gcc); CU=$(px coreutils); SH=$(px bash); PE=$(px patchelf); CM=$(px cmake); NJ=$(px ninja)
NIXP=""
for p in $(nb --impure --expr "(builtins.getFlake \"git+file://$HEAD_TREE\").inputs.nix.packages.\${builtins.currentSystem}.default"); do
  [ -x "$p/bin/nix" ] && { NIXP=$p; break; }
done
for spec in "base driver:$DRV_BASE" "head driver:$DRV_HEAD" "task:$TASK" "gcc:$CC" "cmake:$CM" "ninja:$NJ" "nix:$NIXP"; do
  [ -d "${spec#*:}" ] || die "${spec%%:*} did not build: $(tail -5 "$D/nix-build.err")"
done
say "drivers $(basename "$DRV_BASE") -> $(basename "$DRV_HEAD")"
GATE_PATH="$CC/bin:$CU/bin:$SH/bin:$NIXP/bin:$PE/bin:$TASK/bin:$CM/bin:$NJ/bin"

# A real CMake project: a shared library, an executable linking it, and a
# configure-written header (the kind of file the blanket exists to carry).
mkproj() { # mkproj DIR CACHE_VALUE LINK_FLAG
  local dir=$1
  mkdir -p "$dir/src"
  cat > "$dir/src/CMakeLists.txt" <<'CM'
cmake_minimum_required(VERSION 3.20)
project(bk C)
set(UNUSED_KNOB "default" CACHE STRING "read by nothing")
configure_file(config.h.in config.h)
add_library(inner SHARED inner.c)
add_executable(app main.c)
target_include_directories(app PRIVATE ${CMAKE_CURRENT_BINARY_DIR})
target_link_libraries(app inner)
target_link_options(app PRIVATE ${APP_LINK_FLAG})
CM
  printf '#define BK_VERSION 1\n' > "$dir/src/config.h.in"
  printf 'int inner(void){return 7;}\n' > "$dir/src/inner.c"
  printf '#include "config.h"\nint inner(void);\nint main(void){return inner()+BK_VERSION;}\n' > "$dir/src/main.c"
  reconf "$@"
}
reconf() { # reconf DIR CACHE_VALUE LINK_FLAG: configure, or re-run it in place
  local dir=$1
  ( cd "$dir" && env -i HOME="$D" PATH="$GATE_PATH" cmake -G Ninja -S src -B build \
      -DCMAKE_C_COMPILER="$CC/bin/gcc" -DUNUSED_KNOB="$2" -DAPP_LINK_FLAG="$3" ) \
      >> "$dir/cmake.log" 2>&1 || die "cmake configure failed in $dir: $(tail -3 "$dir/cmake.log")"
}
e() { # e DRIVER DIR TARGET: the pricer's emit, blanket left at its default
  ( cd "$2/build" && env -i HOME="$D" PATH="$1/bin:$GATE_PATH" \
      NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" NIX_CONFIG="experimental-features = $F" \
      "$1/bin/nix-ninja" -t drv "$3" 2>>"$D/emit.err" )
}

mkproj "$D/p1" default ""
mkproj "$D/p2" default ""
for p in p1 p2; do [ -f "$D/$p/build/build.ninja" ] || die "$p has no build.ninja"; done
[ -f "$D/p1/build/CMakeCache.txt" ] && [ -f "$D/p1/build/cmake_install.cmake" ] && [ -d "$D/p1/build/CMakeFiles" ] \
  || die "the configure wrote none of the bookkeeping the subject filters; the fixture cannot see it"
# The link and compile targets, read from the manifest rather than assumed.
LINK=app
COMPILE=$(cd "$D/p1/build" && "$NJ/bin/ninja" -t targets all | sed -n 's/^\(CMakeFiles\/app\.dir\/main\.c\.o\): C_COMPILER.*/\1/p' | head -1)
[ -n "$COMPILE" ] || die "no compile target for main.c in the manifest"

# Several emissions MUST be non-empty JSON; an empty one is a failed emit.
# j runs inside $(...), where die would end only the subshell and its text would
# become the "emission"; it reports on stderr and fails, and every caller stops.
j() { local out; out=$(e "$@"); if [ -z "$out" ] || ! printf '%s' "$out" | jq -e . >/dev/null 2>&1; then
  echo "NO ANSWER: no JSON emission: driver $(basename "$1") dir $2 target $3; $(tail -3 "$D/emit.err")" >&2; return 2; fi
  printf '%s' "$out"; }
H1=$(j "$DRV_HEAD" "$D/p1" "$LINK") || exit 2
H1b=$(j "$DRV_HEAD" "$D/p1" "$LINK") || exit 2
B1=$(j "$DRV_BASE" "$D/p1" "$LINK") || exit 2
B1b=$(j "$DRV_BASE" "$D/p1" "$LINK") || exit 2
if [ "$H1" != "$H1b" ] || [ "$B1" != "$B1b" ]; then
  for pair in "H1 H1b" "B1 B1b"; do set -- $pair
    diff <(printf '%s' "${!1}" | jq -S .) <(printf '%s' "${!2}" | jq -S .) | head -20 | sed "s/^/  $1 vs $2: /"; done
  ls -A "$D/p1/build" | sed 's/^/  build dir: /'
  K=$TMPDIR/nn-bkprice-kept; mkdir -p "$K"; for v in H1 H1b B1 B1b; do printf '%s' "${!v}" > "$K/$v.out"; done; cp "$D/emit.err" "$K/" 2>/dev/null; say "  raw emissions kept in $K"
  die "determinism control failed: one driver emitted two derivations for one tree"
fi
# The compile edge and the link inputs are read before p1 is reconfigured.
CB=$(j "$DRV_BASE" "$D/p1" "$COMPILE") || exit 2
CH=$(j "$DRV_HEAD" "$D/p1" "$COMPILE") || exit 2
# 2a, 2b and the sensitivity control re-run configure in p1 itself.
reconf "$D/p1" default ""
B2a=$(j "$DRV_BASE" "$D/p1" "$LINK") || exit 2; H2a=$(j "$DRV_HEAD" "$D/p1" "$LINK") || exit 2
reconf "$D/p1" changed ""
B2b=$(j "$DRV_BASE" "$D/p1" "$LINK") || exit 2; H2b=$(j "$DRV_HEAD" "$D/p1" "$LINK") || exit 2
reconf "$D/p1" changed "-Wl,--as-needed"
H3=$(j "$DRV_HEAD" "$D/p1" "$LINK") || exit 2
B2c=$(j "$DRV_BASE" "$D/p2" "$LINK") || exit 2; H2c=$(j "$DRV_HEAD" "$D/p2" "$LINK") || exit 2
say "determinism  OK"
[ "$H2b" != "$H3" ] || die "sensitivity control failed: a changed link flag did not move the head link emission"
say "sensitivity  OK  a changed link flag, same directory, moves the head link emission"

# 1. what the link receives, by input name (store paths name the content).
names() { jq -r '[.. | objects | (.inputSrcs? // .inputs?.srcs? // empty)] | flatten | .[] ' 2>/dev/null | sed 's|^/nix/store/[a-z0-9]*-||' | sort -u; }
printf '%s' "$B1" | names > "$D/base.inputs"; printf '%s' "$H1" | names > "$D/head.inputs"
[ -s "$D/base.inputs" ] || die "could not read the base link's input sources (jq shape?)"
say "1. link input sources: base $(wc -l < "$D/base.inputs"), head $(wc -l < "$D/head.inputs")"
comm -23 "$D/base.inputs" "$D/head.inputs" | sed 's/^/   dropped  /'
comm -13 "$D/base.inputs" "$D/head.inputs" | sed 's/^/   added    /'
[ "$B1" = "$H1" ] && say "   link emission: IDENTICAL" || say "   link emission: MOVED (re-keys this link once)"

# 2. what moves each link, one cause per arm.
mv_() { [ "$1" != "$2" ] && echo MOVED || echo unchanged; }
# why A B: the input sources one emission has and the other lacks, by full
# store name, so an input whose CONTENT changed shows as one dropped and one
# added under the same file name. Nothing printed for an unchanged pair.
why() { [ "$1" = "$2" ] && return 0
  comm -3 <(printf '%s' "$1" | jq -r '[.. | objects | (.inputSrcs? // .inputs?.srcs? // empty)] | flatten | .[]' | sed 's|^/nix/store/||' | sort -u) \
          <(printf '%s' "$2" | jq -r '[.. | objects | (.inputSrcs? // .inputs?.srcs? // empty)] | flatten | .[]' | sed 's|^/nix/store/||' | sort -u) \
    | sed 's/^\t/      after   /; t; s/^/      before  /'
  diff <(printf '%s' "$1" | jq -S 'del(.. | .srcs?, .inputSrcs?)') <(printf '%s' "$2" | jq -S 'del(.. | .srcs?, .inputSrcs?)') \
    | command grep '^[<>]' | head -6 | cut -c1-200 | sed 's/^/      outside the input sources: /'; true; }
say "2a. configure re-run, identical values:      base link $(mv_ "$B1" "$B2a"), head link $(mv_ "$H1" "$H2a")"
say "    head:"; why "$H1" "$H2a"
say "2b. configure re-run, UNUSED_KNOB changed:   base link $(mv_ "$B2a" "$B2b"), head link $(mv_ "$H2a" "$H2b")"
say "2c. identical values, another directory:     base link $(mv_ "$B1" "$B2c"), head link $(mv_ "$H1" "$H2c")"
say "    base:"; why "$B1" "$B2c"

# 3. a compile is outside the blanket on both sides.
[ "$CB" = "$CH" ] && say "3. compile $COMPILE: IDENTICAL" || say "3. compile $COMPILE: MOVED"
say "configuration A (local mode, -t drv); blanket at its default limit"
