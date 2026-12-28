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
# ran. Where two steps write in one directory, as two protoc runs do, only what
# they declare is installed; the driver has to say so.
#
#   gates/filled-install-directory-repro.sh <driver-bin>
#
# CONTROL: the 0.3.185 driver fails (exit 1): `theme.sh` does not find `icons`.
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

tree several
cat > build.ninja <<N
rule gen
  command = mkdir -p $PWD/theme && date > \$out && echo \$out > \$out.more
build theme/x: gen ../../src/theme.sh
build theme/y: gen ../../src/theme.sh | theme/x
default theme/y
N
drive
grep -q '^nix-ninja: the install copies theme, which 2 steps name and write in' "$TOP/drive" \
  || { cat "$TOP/drive"; echo "FAIL: nothing is said of a directory that two steps write in"; exit 1; }
echo "PASS: a directory a step filled is installed as the command left it"
