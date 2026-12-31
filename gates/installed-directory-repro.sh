#!/usr/bin/env bash
# A directory that a step writes is installed as real ninja leaves it.
#
# Two directories, `light` and `dark`, go to one place, as the two icon themes
# of breeze-icons 6.33.0 do. Each holds a file `24/i.svg`, a link to it by its
# name, a link to the directory `24`, and a link whose target only the source
# tree has, so that it leads nowhere until all is installed. What CMake installs
# from the driver's build directory is held to what it installs from one the
# command itself filled, name by name, with each link's text.
#
#   gates/installed-directory-repro.sh <driver-bin>
#
# CONTROL: the 0.2.0-dev.184 pair fails (exit 1): links are files, `24@2x` a full
# directory, `late.svg` missing, and `24/i.svg` the light one. The driver of
# 0.2.0-dev.185 with the step program of 0.2.0-dev.184 in NN_GATE_TASK (its store path)
# fails without the last. NO ANSWER where the command's own tree does not
# install the dark file.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
NN=${1:?usage: installed-directory-repro.sh <driver-bin>}
[ -x "$NN" ] || { echo "not executable: $NN" >&2; exit 2; }

b() { nice -n 10 nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
TASK=${NN_GATE_TASK:-$(b "$REPO#nix-ninja-task")}
CC=$(px gcc); BU=$(px binutils); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
CM=$(px cmake)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

TOP=$(mktemp -d -t nn-insttree-XXXXXX); trap 'chmod -R u+w "$TOP" 2>/dev/null; rm -rf "$TOP"' EXIT
mkdir -p "$TOP/src/16"
echo late > "$TOP/src/16/late.svg"
# Nothing of an earlier run is to be known.
cat > "$TOP/src/write.sh" <<S
for t in light dark; do
  mkdir -p \$t/24
  echo \$t $(date +%s%N) > \$t/24/i.svg
  ln -s i.svg \$t/24/name.svg
  ln -s 24 \$t/24@2x
  ln -s ../16/late.svg \$t/24/late.svg
done
S

# tree DIR: a configured build directory, with what CMake would write there.
tree() {
  mkdir -p "$TOP/$1/build"
  cd "$TOP/$1/build"
  printf 'rule gen\n  command = sh $in\nbuild light dark: gen ../../src/write.sh\nbuild all: phony light dark\ndefault all\n' > build.ninja
  local d
  for d in "$TOP/src/" "$TOP/$1/build/light/" "$TOP/$1/build/dark/"; do
    echo "file(INSTALL DESTINATION \"$TOP/$1/out\" TYPE DIRECTORY FILES \"$d\")"
  done > cmake_install.cmake
}
installed() {
  (cd "$TOP/$1/build" && "$CM/bin/cmake" -P cmake_install.cmake) > "$TOP/$1/log"
  (cd "$TOP/$1/out" && find . \( -type l -printf '%p -> %l\n' \) -o -type d -printf '%p/\n' -o -printf '%p\n' | sort; cat 24/i.svg)
}

tree plain
bash "$TOP/src/write.sh"
# CMake takes files less than a second apart for the same one.
touch -d '1 minute ago' light/24/i.svg
installed plain > "$TOP/want"
grep -q '^dark' "$TOP/want" || { echo "NO ANSWER: cmake does not install the dark file"; exit 2; }

tree ours
# Built, and placed again for the install, as a package does.
for all in '' NIX_NINJA_MATERIALIZE_ALL=1; do
  env -i HOME="$HOME" $all \
    PATH="$(dirname "$NN"):$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="extra-experimental-features = $F" \
    "$NN" > "$TOP/drive" 2>&1 || { tail -20 "$TOP/drive"; echo "FAIL: the driver fails"; exit 1; }
done
installed ours > "$TOP/got"
diff "$TOP/want" "$TOP/got" || { echo "FAIL: a written directory is installed as another one"; exit 1; }
echo "PASS: a written directory is installed as the command left it"
