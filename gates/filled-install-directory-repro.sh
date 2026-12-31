#!/usr/bin/env bash
# A directory the install copies has all that the step filling it wrote there.
#
# breeze-gtk 6.8.4 declares two files of a theme, and its script writes the
# rest of it too, a source directory copied whole among that. Here `theme.sh`
# declares `theme/index`, writes one more file, and copies `icons` from the
# source tree: a program, a link to a file, one to a directory, one that leads
# nowhere, and an empty directory. A second step copies `icons` by its command
# line, and a third reads the undeclared file. Configure left `theme/conf`.
# What CMake installs is held to what it installs after the commands themselves
# ran. Where several steps fill one directory, as two protoc runs do, all of it
# is installed, and a step that reads it has the files of those it depends on.
#
#   gates/filled-install-directory-repro.sh <driver-bin>
#
# CONTROL: the 0.2.0-dev.185 driver fails (exit 1): `theme.sh` does not find `icons`.
# The 0.2.0-dev.187 driver fails at the directory that several steps fill.
# NO ANSWER where the commands' own tree does not install the undeclared file.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
NN=${1:?usage: filled-install-directory-repro.sh <driver-bin>}
[ -x "$NN" ] || { echo "not executable: $NN" >&2; exit 2; }

b() { nice -n 10 nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
TASK=${NN_GATE_TASK:-$(b "$REPO#nix-ninja-task")}
CC=$(px gcc); BU=$(px binutils); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
CM=$(px cmake)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

TOP=$(mktemp -d -t nn-filled-XXXXXX); trap 'chmod -R u+w "$TOP" 2>/dev/null; rm -rf "$TOP"' EXIT
mkdir -p "$TOP/src/icons/24" "$TOP/src/icons/none"
# Nothing of an earlier run is to be known.
date +%s%N > "$TOP/src/icons/24/i.svg"
echo '#!/bin/sh' > "$TOP/src/icons/run"
chmod +x "$TOP/src/icons/run"
ln -s i.svg "$TOP/src/icons/24/name.svg"
ln -s 24 "$TOP/src/icons/24@2x"
ln -s ../gone.svg "$TOP/src/icons/24/late.svg"
cat > "$TOP/src/theme.sh" <<'S'
mkdir -p "$1/css"
echo index > "$1/index"
echo css > "$1/css/a.css"
cp -r ../../src/icons "$1"
S

# tree DIR: a configured build directory, with what CMake would write there.
tree() {
  mkdir -p "$TOP/$1/build/theme"
  cd "$TOP/$1/build"
  echo conf > theme/conf
  cat > build.ninja <<N
rule theme
  command = sh ../../src/theme.sh $PWD/theme
rule args
  command = mkdir -p args && cp -r ../../src/icons args && echo index > \$out
rule read
  command = cat \$in theme/css/a.css > \$out && ls $PWD/theme > /dev/null
build theme/index: theme ../../src/theme.sh
build args/index: args
build read.txt: read theme/index
build all: phony theme/index args/index read.txt
default all
N
  echo "file(INSTALL DESTINATION \"$TOP/$1/out\" TYPE DIRECTORY FILES \"$PWD/theme\" \"$PWD/args\")" > cmake_install.cmake
}
installed() {
  (cd "$TOP/$1/build" && "$CM/bin/cmake" -P cmake_install.cmake) > "$TOP/$1/log"
  (cd "$TOP/$1/out" && find . \( -type l -printf '%p -> %l\n' \) -o -type d -printf '%p/\n' -o -printf '%p %m\n' | sort; cat theme/icons/24/i.svg theme/css/a.css)
}

tree plain
bash "$TOP/src/theme.sh" "$PWD/theme"
mkdir -p args && cp -R ../../src/icons args && echo index > args/index
installed plain > "$TOP/want"
grep -q 'css/a.css' "$TOP/want" || { echo "NO ANSWER: cmake does not install the undeclared file"; exit 2; }

tree ours
drive() {
  env -i HOME="$HOME" "$@" \
    PATH="$(dirname "$NN"):$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="extra-experimental-features = $F" \
    "$NN" > "$TOP/drive" 2>&1 || { tail -20 "$TOP/drive"; echo "FAIL: the driver fails"; exit 1; }
}
# Built, and placed again for the install, as a package does.
drive
drive NIX_NINJA_MATERIALIZE_ALL=1
installed ours > "$TOP/got"
diff "$TOP/want" "$TOP/got" || { echo "FAIL: a directory a step filled is installed as another one"; exit 1; }

# Two steps fill one directory, and `c` goes on from what `a` left. `one.txt` has
# only the files of the step it depends on, whichever of the two ends first.
several() {
  tree "$1"
  cat > build.ninja <<N
rule gen
  command = mkdir -p $PWD/theme && sleep \$wait && date > \$out && echo \$name > \$out.more
rule look
  command = ls $PWD/theme > \$out
build theme/a: gen ../../src/theme.sh
  name = a
  wait = $2
build theme/b: gen ../../src/theme.sh
  name = b
  wait = $3
build theme/c: gen ../../src/theme.sh | theme/a
  name = c
  wait = 0
build one.txt: look | theme/a
build late.txt: look | theme/b theme/c
default late.txt one.txt
N
  echo "$1 $2 $3" > ../../src/theme.sh
  echo "file(INSTALL DESTINATION \"$TOP/$1/out\" TYPE DIRECTORY FILES \"$PWD/theme\")" > cmake_install.cmake
  drive
  cp one.txt "$TOP/$1/one.first"
  drive NIX_NINJA_MATERIALIZE_ALL=1
  # The directory holds the files of the step now, and its input is another.
  echo again >> ../../src/theme.sh
  drive NIX_NINJA_MATERIALIZE_ALL=1
  (cd "$TOP/$1/build" && "$CM/bin/cmake" -P cmake_install.cmake) > "$TOP/$1/log"
  (cd "$TOP/$1/out/theme" && for f in *; do echo "$f $(grep -c . "$f")"; done; cat ./*.more) > "$TOP/$1/names"
}
several first 0 3
several second 3 0
printf '%s\n' 'a 1' 'a.more 1' 'b 1' 'b.more 1' 'c 1' 'c.more 1' 'conf 1' a b c > "$TOP/want"
for d in first second; do
  diff "$TOP/want" "$TOP/$d/names" || { echo "FAIL: $d: files of a directory that several steps fill are not installed"; exit 1; }
  cmp "$TOP/$d/one.first" "$TOP/$d/build/one.txt" || { echo "FAIL: $d: a later run gives a step other files"; exit 1; }
  if grep -qx 'b' "$TOP/$d/build/one.txt" || ! grep -qx 'a.more' "$TOP/$d/build/one.txt"; then
    cat "$TOP/$d/build/one.txt"; echo "FAIL: $d: a step is given the files of another than the one it depends on"; exit 1
  fi
  grep -qx 'b.more' "$TOP/$d/build/late.txt" && grep -qx 'c.more' "$TOP/$d/build/late.txt" \
    || { cat "$TOP/$d/build/late.txt"; echo "FAIL: $d: a step lacks files of a directory that two others fill"; exit 1; }
done
cmp "$TOP/first/build/one.txt" "$TOP/second/build/one.txt" || { echo "FAIL: what a step is given depends on which one ends first"; exit 1; }
echo "PASS: a directory a step filled is installed as the command left it"
