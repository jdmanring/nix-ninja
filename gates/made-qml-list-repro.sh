#!/usr/bin/env bash
# A Qt resource list that a step writes: the QML compiler reads the documents
# it lists, and the type lists of the modules those import.
#
# No edge declares them, and qmlcachegen exits 0 without them with less code in
# its output. The list is not on disk when the driver plans the compile, so its
# contents have to be read from the built copy. The stand-in for the tool does
# what the real one does with the files: it takes what it finds and says nothing
# of the rest. Real ninja beside it says what the output has to hold.
#
#   gates/made-qml-list-repro.sh <driver-bin>
#
# CONTROL: the 0.2.0-dev.187 driver gives the compile the list and none of the files.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
NN=${1:?usage: made-qml-list-repro.sh <driver-bin>}
[ -x "$NN" ] || { echo "not executable: $NN" >&2; exit 2; }

b() { nice -n 10 nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
TASK=${NN_GATE_TASK:-$(b "$REPO#nix-ninja-task")}
CC=$(px gcc); BU=$(px binutils); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); NI=$(px ninja)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

TOP=$(mktemp -d -t nn-qml-list-XXXXXX); trap 'chmod -R u+w "$TOP" 2>/dev/null; rm -rf "$TOP"' EXIT
SALT=$(date +%s%N)
for t in ninja driver; do
  R=$TOP/$t; mkdir -p "$R/build/tools" "$R/build/bin/org/one" "$R/src"; cd "$R/build"
  cat > tools/qmlcachegen <<'S'
#!/bin/sh
say() { [ -e "$1" ] || return 0; while read -r l; do echo "$l"; done < "$1"; }
while [ $# -gt 0 ]; do case $1 in
  -o) out=$2; shift ;; -I) root=$2; shift ;; --resource) list=$2; shift ;; esac; shift; done
{ while read -r l; do case $l in *"<file>"*)
    f=${l#*<file>}; f=${f%%</file>*}; say "${list%/*}/$f" ;; esac; done < "$list"
  say "$root/org/one/qmldir"; say "$root/org/one/one.qmltypes"; } > "$out"
S
  chmod +x tools/qmlcachegen
  echo "Beside {}" > ../src/main.qml
  printf 'import org.one\n// beside %s\n' "$SALT" > ../src/Beside.qml
  printf 'module org.one\ntypeinfo one.qmltypes\n' > bin/org/one/qmldir
  cat > build.ninja <<'N'
rule list
  command = printf '<RCC><qresource>\n<file>../../src/Beside.qml</file>\n</qresource></RCC>\n' > $out
rule types
  command = echo "types of one" > $out
rule qml
  command = ./tools/qmlcachegen --bare -I bin --resource gen/made.qrc -o $out $in
build gen/made.qrc: list
build bin/org/one/one.qmltypes: types
build main_qml.cpp: qml ../src/main.qml | gen/made.qrc bin/org/one/one.qmltypes tools/qmlcachegen
default main_qml.cpp
N
  if [ $t = ninja ]; then "$NI/bin/ninja" > "$TOP/$t.log" 2>&1; else
    env -i HOME="$HOME" PATH="$NIXP/bin:$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$PE/bin:$TASK/bin:$(dirname "$NN")" \
      NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" NIX_CONFIG="extra-experimental-features = $F" "$NN" > "$TOP/$t.log" 2>&1; fi \
    || { echo "NO ANSWER: $t did not build the fixture"; grep -v 'progress\|stats' "$TOP/$t.log" | tail -15; exit 2; }
done
[ "$(grep -c "beside $SALT\|types of one\|module org.one" "$TOP/ninja/build/main_qml.cpp")" = 3 ] \
  || { echo "NO ANSWER: ninja's own output does not hold the three files"; exit 2; }
diff "$TOP/ninja/build/main_qml.cpp" "$TOP/driver/build/main_qml.cpp" \
  && { echo "PASS: a QML compile reads the documents of a resource list that a step writes"; exit 0; }
echo "FAIL: a QML compile lost what a resource list that a step writes names"; exit 1
