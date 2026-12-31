#!/usr/bin/env bash
# With mkCMakePackage, moc reads what a generated header includes
#
# Qt's moc says nothing of a header it does not find, and leaves out of its code
# what depended on it. In a package of mkCMakePackage no step runs while the
# driver plans, so the driver gave AUTOGEN a header that another step writes and
# could not see what that header includes. The project here declares one method
# of a class for each header behind the generated one: another generated header,
# one of the sources, and one that configure wrote. The sources' directory is one
# that the step is not given as a whole.
#
# It is built from a directory named `source`, as a fetched repository is, and
# from one of another name, as an archive has. CMake writes full paths, and what
# follows the headers looked for them below `/build/source` in any package.
#
#   PASS       the program knows all three methods
#   FAIL       it was built and does not, or was not built
#   NO ANSWER  the project does not evaluate
#
#   gates/autogen-generated-include-repro.sh [FLAKE]
#
# CONTROL: 0.2.0-dev.187 builds a program that does not know all of them from `source`,
# and no program from the other. Configuration C, a minute.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
FLAKE=${1:-git+file://$REPO?shallow=1}
TOP=$(mktemp -d -t nn-autogen-c-XXXXXX); trap 'rm -rf "$TOP"' EXIT
mkdir -p "$TOP/src/inc"
cat > "$TOP/src/CMakeLists.txt" <<'C'
cmake_minimum_required(VERSION 3.20)
project(behind CXX)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 REQUIRED COMPONENTS Core)
set(G ${CMAKE_BINARY_DIR}/gen)
file(WRITE ${G}/configured.h "#define CONFIGURED\n")
file(WRITE ${CMAKE_BINARY_DIR}/first.in "#include \"second.h\"\n#include \"source.h\"\n#include \"configured.h\"\n")
file(WRITE ${CMAKE_BINARY_DIR}/second.in "#define SECOND\n")
foreach(h first second)
  add_custom_command(OUTPUT ${G}/${h}.h COMMAND ${CMAKE_COMMAND} -E copy ${CMAKE_BINARY_DIR}/${h}.in ${G}/${h}.h
    DEPENDS ${CMAKE_BINARY_DIR}/${h}.in)
endforeach()
add_custom_target(headers DEPENDS ${G}/first.h ${G}/second.h)
add_executable(app main.cpp thing.h)
add_dependencies(app headers)
target_include_directories(app PRIVATE ${G} inc)
target_link_libraries(app Qt6::Core)
C
echo '#define SOURCE' > "$TOP/src/inc/source.h"
# A directory of so many files, with a Python package among them, is taken for
# one of modules, and a step is given the package alone.
for i in {1..1100}; do echo > "$TOP/src/inc/other$i.h"; done
mkdir "$TOP/src/inc/tool"
echo > "$TOP/src/inc/tool/__init__.py"
cat > "$TOP/src/thing.h" <<'C'
#pragma once
#include <QObject>
#include "first.h"
class Thing : public QObject {
  Q_OBJECT
public:
#ifdef SECOND
  Q_INVOKABLE void second() {}
#endif
#ifdef SOURCE
  Q_INVOKABLE void source() {}
#endif
#ifdef CONFIGURED
  Q_INVOKABLE void configured() {}
#endif
};
C
cat > "$TOP/src/main.cpp" <<'C'
#include <cstdio>
#include "thing.h"
int main() {
  const QMetaObject *m = Thing().metaObject();
  for (int i = m->methodOffset(); i < m->methodCount(); i++)
    std::printf("%s ", m->method(i).name().constData());
}
C
sed -i 's/#include "thing.h"/#include <QMetaMethod>\n&/' "$TOP/src/main.cpp"

cp -r "$TOP/src" "$TOP/source"
mv "$TOP/src" "$TOP/behind-1.2"
for name in source behind-1.2; do
  drv="(let f = builtins.getFlake \"$FLAKE\"; s = builtins.currentSystem;
    p = f.inputs.nixpkgs.legacyPackages.\${s}.extend f.overlays.internal;
    in p.mkCMakePackage { name = \"autogen-behind\"; src = $TOP/$name; target = \"app\";
      buildInputs = [ p.qt6.qtbase ]; dontWrapQtApps = true; })"
  nix eval --extra-experimental-features "$F" --impure --raw --expr "$drv.drvPath" > "$TOP/log" 2>&1 \
    || { tail -5 "$TOP/log"; echo "NO ANSWER: the project does not evaluate"; exit 2; }
  out=$(nice -n 10 nix build --extra-experimental-features "$F" --impure --no-link --print-out-paths --expr "$drv.target" 2> "$TOP/log") \
    || { tail -25 "$TOP/log"; echo "FAIL: $name: not built"; exit 1; }
  got=$("$out/app")
  [ "$got" = "second source configured " ] || { echo "FAIL: $name: the program knows of '$got', not of all three methods"; exit 1; }
done
echo "PASS: moc read all that a generated header includes"
