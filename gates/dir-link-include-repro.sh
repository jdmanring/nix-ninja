#!/usr/bin/env bash
# A compile reads its tree through links to directories and through climbs.
#
# A step holds files, each at the place it is declared for. Three ways in which
# that was another tree than the one real gcc reads, each compiled here and
# each stopping the compile where the tree is not the same:
#
#   next    `-I../inc -I../a/linc -I../gen`, `a/linc` a link to `inc`. gcc leaves
#           the link out as `inc` again, and `#include_next` goes on to `gen`.
#           As a directory of its own it was searched, and gave `inc`'s header
#           a second time.
#   climb   `"../a/linc/../deep/y.h"`: the kernel climbs out of where the link
#           leads, `far/inc`. The driver took the climb off the text and
#           refused: `Required file not found ../a/deep/y.h`.
#   twice   `"../one/../two/../z.h"`: both `one` and `two` have to be there, and
#           nothing is read from either. Only the first was made.
#
#   gates/dir-link-include-repro.sh <driver-bin>
#
# CONTROL: the 0.3.179 driver fails all three (exit 1, `failed: next climb
# twice`). gcc itself compiles each in the tree first, or this is NO ANSWER.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
NN=${1:?usage: dir-link-include-repro.sh <driver-bin>}
[ -x "$NN" ] || { echo "not executable: $NN" >&2; exit 2; }

b() { nice -n 10 nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
TASK=$(b "$REPO#nix-ninja-task")
CC=$(px gcc); BU=$(px binutils); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
SED=$(px gnused); GREP=$(px gnugrep)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)


TOP=$(mktemp -d -t nn-dirlink-XXXXXX); trap 'chmod -R u+w "$TOP" 2>/dev/null; rm -rf "$TOP"' EXIT
cd "$TOP"
mkdir -p src a gen one two far/inc far/deep .nn-cc
ln -s far/inc inc
ln -s ../far/inc a/linc
printf '#ifdef SEEN\n#error the same header twice\n#endif\n#define SEEN\n#include_next <n.h>\n' > inc/n.h
echo 'int gen_n;' > gen/n.h
echo 'int far_y;' > far/deep/y.h
echo 'int top_z;' > z.h
printf '#include <n.h>\nint *p = &gen_n;\n' > src/next.c
printf '#include "../a/linc/../deep/y.h"\nint *p = &far_y;\n' > src/climb.c
printf '#include "../one/../two/../z.h"\nint *p = &top_z;\n' > src/twice.c

failed=
cd src
for u in next climb twice; do
  cmd="$CC/bin/gcc -I../inc -I../a/linc -I../gen -c $u.c -o $u.o"
  ( PATH="$BU/bin:$CU/bin:$PATH" $cmd ) || { echo "NO ANSWER: gcc itself does not compile $u.c"; exit 2; }
  rm "$u.o"
  printf 'rule cc\n  command = %s\n  deps = gcc\nbuild %s.o: cc %s.c\n' "$cmd" "$u" "$u" > "$TOP/.nn-cc/$u.ninja"
  if out=$(env -i HOME="$HOME" \
    PATH="$(dirname "$NN"):$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin:$SED/bin:$GREP/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="extra-experimental-features = $F" \
    NIX_NINJA_NO_BUILD_DIR_SCAN=1 \
    "$NN" -f "$TOP/.nn-cc/$u.ninja" "$u.o" 2>&1) && [ -e "$u.o" ]; then
    echo "$u: compiled"
  else
    failed="$failed $u"
    echo "$u: FAILED"; tail -12 <<<"$out" | sed 's/^/  /'
  fi
done
[ -z "$failed" ] || { echo "FAIL: failed:$failed"; exit 1; }
echo "PASS: a compile reads through links and climbs what gcc reads in the tree"
