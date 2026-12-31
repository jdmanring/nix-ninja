#!/usr/bin/env bash
# A Qt project that moves CMake's autogen directory builds as ninja builds it
#
# AUTOGEN_BUILD_DIR moves what moc writes to a directory of any name, and only
# the plan CMake writes for the step says where. The driver knew the directory
# by its usual name, so a compile did not find `main.moc`, and a second run took
# the first one's files for the project's. The plan alone names the compiler and
# moc too. The project keeps a header of its own in the directory, which moc has
# to read: a class is declared only where the header sets a macro, and moc says
# nothing of a header it does not find. So it is with one in a directory of the
# sources with more files than a step is given.
#
# The same project is built with the directory moved and in its usual place, by
# ninja and by the driver: everything placed, then again, then after an edit.
#
#   PASS       the program runs after each, and what moc wrote is what it writes
#              under ninja
#   FAIL       a build fails, or a file is missing or another one
#   NO ANSWER  the project does not build with ninja
#
#   gates/moved-autogen-repro.sh <driver-bin>
#
# CONTROL: the 0.2.0-dev.187 driver fails at the first build. Configuration A, a minute.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
NN=${1:?usage: moved-autogen-repro.sh <driver-bin>}
[ -x "$NN" ] || { echo "not executable: $NN" >&2; exit 2; }

b() { nice -n 10 nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
TASK=${NN_GATE_TASK:-$(b "$REPO#nix-ninja-task")}
CC=$(px gcc); BU=$(px binutils); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf)
CM=$(px cmake); NJ=$(px ninja); QT=$(px qt6.qtbase)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

TOP=$(mktemp -d -t nn-autogen-XXXXXX); trap 'chmod -R u+w "$TOP" 2>/dev/null; rm -rf "$TOP"' EXIT
mkdir "$TOP/src"
cat > "$TOP/src/CMakeLists.txt" <<'C'
cmake_minimum_required(VERSION 3.20)
project(moved CXX)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 REQUIRED COMPONENTS Core)
file(WRITE ${CMAKE_BINARY_DIR}/${WHERE}/config.h "#define HAS_THING\n")
add_executable(app main.cpp thing.h thing.cpp)
set_target_properties(app PROPERTIES AUTOGEN_BUILD_DIR ${CMAKE_BINARY_DIR}/${WHERE})
target_include_directories(app PRIVATE ${CMAKE_BINARY_DIR}/${WHERE} wide)
target_link_libraries(app Qt6::Core)
C
cat > "$TOP/src/thing.h" <<'C'
#pragma once
#include <QObject>
#include "config.h"
#include "used.h"
#if defined HAS_THING && defined USED
class Thing : public QObject {
  Q_OBJECT
public:
  int methods() const;
};
#endif
C
cat > "$TOP/src/thing.cpp" <<'C'
#include "thing.h"
int Thing::methods() const { return metaObject()->methodCount(); }
C
# More files than a step is given as a whole, whatever they are.
mkdir "$TOP/src/wide"
echo '#define USED' > "$TOP/src/wide/used.h"
(cd "$TOP/src/wide" && touch other{1..8200}.h)
# Nothing of an earlier run is to be known.
cat > "$TOP/src/main.cpp" <<C
// $(date +%s%N)
#include "thing.h"
class Local : public QObject {
  Q_OBJECT
};
#include "main.moc"
int main() { return Thing().methods() > 0 && Local().metaObject()->methodCount() > 0 ? 0 : 1; }
C

TOOLS=$CM/bin:$NJ/bin:$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$NIXP/bin:$TASK/bin:$PE/bin
# run WHERE BY LABEL PROGRAM [VAR=VALUE...]
run() {
  local dir=$TOP/$1/$2/build label=$3 program=$4
  shift 4
  (cd "$dir" && env -i HOME="$HOME" PATH="$(dirname "$NN"):$TOOLS" "$@" \
    NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
    NIX_CONFIG="extra-experimental-features = $F" \
    "$program" > "$TOP/log" 2>&1 && ./app) || { tail -25 "$TOP/log"; echo "$bad: $label"; exit "$rc"; }
}
for where in gen app_autogen; do
  for by in ninja driver; do
    mkdir -p "$TOP/$where/$by"
    cp -r "$TOP/src" "$TOP/$where/$by/src"
    env -i HOME="$HOME" PATH="$TOOLS" "$CM/bin/cmake" -S "$TOP/$where/$by/src" -B "$TOP/$where/$by/build" \
      -G Ninja -DWHERE=$where -DCMAKE_CXX_COMPILER="$CC/bin/g++" -DCMAKE_PREFIX_PATH="$QT" \
      -DQt6_DIR="$QT/lib/cmake/Qt6" > "$TOP/log" 2>&1 || { tail -5 "$TOP/log"; echo "NO ANSWER: cmake fails"; exit 2; }
  done
  bad="NO ANSWER" rc=2
  run $where ninja "$where: ninja" "$NJ/bin/ninja"
  bad=FAIL rc=1
  run $where driver "$where: the first build" "$NN" NIX_NINJA_MATERIALIZE_ALL=1
  # What moc wrote; the .d files and the logs beside it hold paths and times.
  for by in ninja driver; do
    (cd "$TOP/$where/$by/build/$where" && find . -type f ! -name '*.d' ! -name deps ! -name timestamp -o -type l | sort \
      | while read -r f; do echo "== $f"; sed "s|$TOP/$where/$by|TOP|g" "$f"; done) > "$TOP/$where/$by.files"
  done
  diff "$TOP/$where/ninja.files" "$TOP/$where/driver.files" > "$TOP/log" \
    || { head -20 "$TOP/log"; echo "FAIL: $where: moc's files are not those it writes under ninja"; exit 1; }
  grep -q 'moc_thing.cpp$' "$TOP/$where/ninja.files" || { echo "NO ANSWER: moc did not read the project's header"; exit 2; }
  run $where driver "$where: the second build" "$NN" NIX_NINJA_MATERIALIZE_ALL=1
  echo '// edited' >> "$TOP/$where/driver/src/thing.h"
  run $where driver "$where: the build after an edit" "$NN" NIX_NINJA_MATERIALIZE_ALL=1
done
echo "PASS: a moved autogen directory is built, read and built again as the usual one"
