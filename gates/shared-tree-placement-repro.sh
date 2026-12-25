#!/usr/bin/env bash
# Two steps fill one directory, and the build dir must hold what both wrote.
# KI18n compiles a package's catalogs and copies its scripts from two custom
# targets into one `locale`, which the install copies whole. Placement took one
# output per path, so the last step's files were the only ones there: ki18n
# 6.32.0 installed its scripts and none of its 104 translations (configuration
# B, 2026-12-23).
#
# The scripts are stand-ins under the names the driver reads, run by the real
# cmake. Each writes one file, and both files must be placed with their own
# contents, whichever step finishes last: each order is forced once by making
# the other step wait. The control is a driver from before the fix
# (NN_CONTROL_REV), which must lose one of them.
#
# Configuration A. Needs a builder-rpc-v0 daemon. Run from a checkout.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CONTROL=${NN_CONTROL_REV:-8cb03f0}
b() { nice -n 10 nix build --cores "${NN_GATE_CORES:-8}" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
NN=$(b "$REPO#nix-ninja"); TASK=$(b "$REPO#nix-ninja-task")
rev=$(git -C "$REPO" rev-parse --verify "$CONTROL^{commit}") \
  || { echo "NO ANSWER: the control revision $CONTROL is not in this checkout"; exit 2; }
NN_OLD=$(b "git+file://$REPO?rev=$rev#nix-ninja") \
  || { echo "NO ANSWER: the control driver did not build"; exit 2; }
CC=$(px gcc); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); CM=$(px cmake)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

D=$(mktemp -d -t nn-sharedtree-XXXXXX)
N=${D##*/}
drive() { # drive <driver> <dir> <po delay> <ts delay>
  local dir=$D/$2 rc=0
  mkdir -p "$dir/build" "$dir/po/fr/scripts"
  # Copied, as KI18n's script does: the driver reads a file(WRITE) by itself
  # and would keep that file without the directory.
  echo "$N po" > "$dir/po/fr/kcm.po"; echo "$N ts" > "$dir/po/fr/scripts/kcm.js"
  for k in "po $3 kcm.po" "ts $4 scripts/kcm.js"; do
    read -r kind delay file <<< "$k"
    # shellcheck disable=SC2016 # cmake expands these, not the shell
    printf 'execute_process(COMMAND ${CMAKE_COMMAND} -E sleep %s)\nfile(COPY "${PO_DIR}/fr/%s" DESTINATION "${COPY_TO}/fr")\n' \
      "$delay" "$file" > "$dir/build-${kind}files.cmake"
  done
  cat > "$dir/build/build.ninja" <<EOF
rule k
  command = $CM/bin/cmake -DCOPY_TO=$dir/build/locale -DPO_DIR=$dir/po -P $dir/build-\$kind.cmake
build CMakeFiles/pofiles-0a: k
  kind = pofiles
build CMakeFiles/tsfiles-0a: k
  kind = tsfiles
build all: phony CMakeFiles/pofiles-0a CMakeFiles/tsfiles-0a
EOF
  (cd "$dir/build" && env -i HOME="$D" PATH="$1/bin:$CC/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" NIX_NINJA_MATERIALIZE_ALL=1 \
    NIX_CONFIG="experimental-features = $F" "$1/bin/nix-ninja" all) > "$dir.log" 2>&1 || rc=$?
  [ "$rc" = 0 ] || { echo "NO ANSWER: the $2 drive exited $rc"; tail -n 6 "$dir.log"; echo "  kept: $D"; exit 2; }
}
held() { # held <dir>: how many of the two files are placed with their own contents
  local n=0
  if [ "$(cat "$D/$1/build/locale/fr/kcm.po" 2>/dev/null)" = "$N po" ]; then n=$((n + 1)); fi
  if [ "$(cat "$D/$1/build/locale/fr/kcm.js" 2>/dev/null)" = "$N ts" ]; then n=$((n + 1)); fi
  echo "$n"
}
drive "$NN" po-last 3 0; drive "$NN" ts-last 0 3; drive "$NN_OLD" control 0 3
echo "files placed of 2: po-last=$(held po-last) ts-last=$(held ts-last) control=$(held control)"
[ "$(held control)" = 1 ] || { echo "NO ANSWER: the control placed $(held control) of 2, so it does not show the defect"; echo "  kept: $D"; exit 2; }
if [ "$(held po-last)" != 2 ] || [ "$(held ts-last)" != 2 ]; then
  echo "FAIL: a step's files were lost from a directory two steps fill"; echo "  kept: $D"; exit 1
fi
rm -rf "$D"
echo "PASS: both steps' files are in the directory they share, in either order"
