#!/usr/bin/env bash
# A compile reads its tree through links to directories and through climbs.
#
# A step holds files, each at the place it is declared for. Eight ways in which
# that was another tree than the one real gcc reads, each compiled here and
# each but the last two stopping the compile where the tree is not the same:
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
#   inside  `-Inest`, `<sub/../w.h>`: `nest/sub` has to be there, and a directory
#           inside the build directory was not made.
#   back    a step makes the source, and a header it includes comes back by the
#           build directory's name, `"../src/own.h"`. The step ran in a
#           directory of another name.
#   through a step makes the source, `"../empty/../z.h"`: nothing is read from
#           `empty`, which was looked for beside the source's copy in the store.
#   header  a header found through `-isystem` is a link itself: gcc goes on beside
#           the file it names, since that path is the shorter one. The step had
#           a copy, and read the other `beside.h` without a word.
#   plain   a header found through `-isystem` has a name without a suffix, as
#           `QString` has. The step had it as a link into the store, whose path
#           is the shorter one, and read the other `part.h` in the same way.
#
#   gates/dir-link-include-repro.sh <driver-bin>
#
# CONTROL: the 0.3.179 driver fails seven (exit 1, `failed: next climb twice
# inside through header plain`), 0.3.180 five (`failed: inside back through
# header plain`), 0.3.181 three (`failed: through header plain`), 0.3.182 and
# 0.3.183 one (`failed: plain`). gcc itself compiles each in the tree first, or
# this is NO ANSWER.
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
mkdir -p src/nest/sub a gen one two empty far/inc far/deep .nn-cc
ln -s far/inc inc
ln -s ../far/inc a/linc
printf '#ifdef SEEN\n#error the same header twice\n#endif\n#define SEEN\n#include_next <n.h>\n' > inc/n.h
echo 'int gen_n;' > gen/n.h
echo 'int far_y;' > far/deep/y.h
echo 'int top_z;' > z.h
printf '#include <n.h>\nint *p = &gen_n;\n' > src/next.c
printf '#include "../a/linc/../deep/y.h"\nint *p = &far_y;\n' > src/climb.c
printf '#include "../one/../two/../z.h"\nint *p = &top_z;\n' > src/twice.c
echo 'int nest_w;' > src/nest/w.h
printf '#include <sub/../w.h>\nint *p = &nest_w;\n' > src/inside.c
echo 'int src_own;' > src/own.h
echo '#include "../src/own.h"' > gen/back.h
printf '#include <back.h>\nint *p = &src_own;\n' > src/back.txt
printf '#include "../empty/../z.h"\nint *p = &top_z;\n' > src/through.txt
# A name longer than the real path of what is below it.
long=$(printf 'l%.0s' {1..200})
mkdir "$long" real
echo '#include "beside.h"' > real/r.h
echo '#define SIDE right' > real/beside.h
echo '#define SIDE wrong' > "$long/beside.h"
ln -s ../real/r.h "$long/l.h"
printf '#include <l.h>\nint SIDE;\n' > src/header.c
mkdir other
echo '#include "part.h"' > "$long/Core"
printf '#undef SIDE\n#define SIDE right\n' > "$long/part.h"
printf '#undef SIDE\n#define SIDE wrong\n' > other/part.h
# The step is given the other one only where the unit reads it too.
printf '#include <part.h>\n#include <Core>\nint SIDE;\n' > src/plain.c

failed=
cd src
for u in next climb twice inside back through header plain; do
  dirs='-I../inc -I../a/linc -I../gen -Inest'
  # From a directory beside `src` its climb leads to the same file.
  [ "$u" != through ] || dirs=-Inest
  [ "$u" != header ] || dirs="-isystem ../$long"
  [ "$u" != plain ] || dirs="-isystem ../other -isystem ../$long"
  cmd="$CC/bin/gcc $dirs -c $u.c -o $u.o"
  made=
  if [ -e "$u.txt" ]; then
    cp "$u.txt" "$u.c"
    made="rule copy\\n  command = cp \$in \$out\\nbuild $u.c: copy $u.txt\\n"
  fi
  ( PATH="$BU/bin:$CU/bin:$PATH" $cmd ) || { echo "NO ANSWER: gcc itself does not compile $u.c"; exit 2; }
  case $u in
    header | plain) grep -q right "$u.o" || { echo "NO ANSWER: gcc itself reads the other header in $u.c"; exit 2; } ;;
  esac
  rm "$u.o"
  [ -z "$made" ] || rm "$u.c"
  printf 'rule cc\n  command = %s\n  deps = gcc\nbuild %s.o: cc %s.c\n' "$cmd" "$u" "$u" > "$TOP/.nn-cc/$u.ninja"
  printf "$made" >> "$TOP/.nn-cc/$u.ninja"
  if out=$(env -i HOME="$HOME" \
    PATH="$(dirname "$NN"):$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin:$SED/bin:$GREP/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="extra-experimental-features = $F" \
    NIX_NINJA_NO_BUILD_DIR_SCAN=1 \
    "$NN" -f "$TOP/.nn-cc/$u.ninja" "$u.o" 2>&1) && [ -e "$u.o" ] && ! grep -q wrong "$u.o"; then
    echo "$u: compiled"
  else
    failed="$failed $u"
    echo "$u: FAILED"; tail -12 <<<"$out" | sed 's/^/  /'
  fi
done
[ -z "$failed" ] || { echo "FAIL: failed:$failed"; exit 1; }
echo "PASS: a compile reads through links and climbs what gcc reads in the tree"
