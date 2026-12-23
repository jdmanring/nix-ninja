#!/usr/bin/env bash
# A LOCAL EDGE, on configuration B: qtwebengine's gn generator and the
# nested `ninja -C` over the tree it writes, run by the outer driver in the
# package sandbox instead of as task derivations (crates/nix-ninja/src/
# local_edge.rs).
#
# The fixture is the qtwebengine shape reduced. A `cmake -P
# .../cmake/QtGnGen.cmake` edge writes sub/build.ninja (two compiles, an
# archive, a stamp) and sub/archives.rsp, which it declares; an outer edge
# runs `cmake -E env K=V <drop-in ninja> -j1 -C sub T.stamp`, the drop-in
# the shape of the consumer's nn-ninja-shim.sh plain branch (sets
# NIX_NINJA_MATERIALIZE_ALL, execs NN_NIX_NINJA); an outer link takes the
# inner archive through `@sub/archives.rsp`. The outer driver runs at -j 3.
# A third edge is the one Corrosion writes for a crate: `cmake -E env` with a
# quoted assignment, then `cargo rustc` (a stub that compiles one file). It
# declares the custom target's name, which no command ever writes, and the
# target's post-build copy (CMake's `.util` edge) names it as an input.
#
# A second fixture is an ExternalProject as CMake's manual writes one, taken
# from corrosion's install test: no compiler named, the prefix named after the
# project, and an outer edge that runs the program it installs. A third arm
# builds it with no drop-in and the compiler named, so its steps are tasks:
# the program is then found only in the installed tree, which shares its graph
# name with the project's target.
#
#   PASS   the outer build succeeds and its app runs, the inner driver
#          derived its four tasks itself, it ran at width 3 over the
#          command's -j1, exactly one `ran local edge` line per edge, AND
#          the control (NIX_NINJA_NO_LOCAL_EDGES=1, same tree) fails; for the
#          ExternalProject the same, its compile a task of the inner driver
#          A second pass keeps each edge whose outputs are all there and
#          re-derives nothing; the crate, whose declared name no command
#          writes, runs again and the nested ninja behind it does too; the
#          generator runs again only once its script is edited. Where a pass
#          stops after one local edge ran, or inside the next, the pass after
#          it runs that next one again
#   FAIL   otherwise
#   NO ANSWER (exit 2)  the derivation did not build
#   NN_GATE_SRC=<dir>   take driver and task binary from that tree
#   NN_PROBE_REV=<rev>  or from that revision
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
FLAKE=$REPO
if [ -n "${NN_PROBE_REV:-}" ]; then
  W=$(mktemp -d -t nn-localedge-wt-XXXXXX)
  git -C "$REPO" worktree add -q --detach "$W" "$NN_PROBE_REV" || exit 2
  trap 'git -C "$REPO" worktree remove --force "$W" >/dev/null 2>&1 || true' EXIT
  FLAKE=$W; echo "driver and task binary from $NN_PROBE_REV"
fi
[ -n "${NN_GATE_SRC:-}" ] && FLAKE=$NN_GATE_SRC

# The fixture, sourced by the builder. `$S` is the arm's root. It reaches the
# builder as a file (`builtins.path`), so nix interpolates nothing in it.
SETUP=$(cat <<'SH'
arm() {
  S=$1; mkdir -p "$S/cmake" "$S/build"
  printf 'int a(void){return 1;}\n' > "$S/a.c"
  printf 'int b(void){return 2;}\n' > "$S/b.c"
  printf '#include <stdio.h>\nint a(void); int b(void); int crate(void);\nint main(void){ if (a()+b()==3) puts("local edge ok"); return a()+b()+crate(); }\n' > "$S/main.c"
  printf 'int crate(void){return -3;}\n' > "$S/crate.c"
  cat > "$S/sub.ninja.in" <<'EOF'
rule cc
  command = gcc -c $in -o $out
rule ar
  command = ar rcs $out $in
rule stamp
  command = touch $out
build a.o: cc ../../a.c
build b.o: cc ../../b.c
build libinner.a: ar a.o b.o
build T.stamp: stamp libinner.a
EOF
  cat > "$S/cmake/QtGnGen.cmake" <<'EOF'
configure_file(${SRC}/sub.ninja.in ${BUILD_DIR}/build.ninja COPYONLY)
file(WRITE ${BUILD_DIR}/archives.rsp "sub/libinner.a")
EOF
  cat > "$S/build/build.ninja" <<EOF
rule CUSTOM_COMMAND
  command = \$COMMAND
rule cc
  command = gcc -c \$in -o \$out
rule link
  command = gcc -o \$out \$in @sub/archives.rsp
build sub/archives.rsp: CUSTOM_COMMAND $S/cmake/QtGnGen.cmake
  COMMAND = cd $S/build && $CMAKE -DBUILD_DIR=$S/build/sub -DSRC=$S -P $S/cmake/QtGnGen.cmake
build sub/T.stamp: CUSTOM_COMMAND | _cargo-build_crate || sub/archives.rsp
  COMMAND = cd $S/build && $CMAKE -E env NN_FIXTURE=1 $NIX_BUILD_TOP/nn-bin/ninja -j1 -C $S/build/sub T.stamp
  pool = console
build CMakeFiles/_cargo-build_crate | crate.o: CUSTOM_COMMAND ../crate.c
  COMMAND = cd $S/build && $CMAKE -E env CC_x86_64-unknown-linux-gnu=gcc "RUSTFLAGS=-C strip=none" $NIX_BUILD_TOP/nn-bin/cargo rustc --lib
build CMakeFiles/_cargo-build_crate.util | copied/crate.o: CUSTOM_COMMAND crate.o CMakeFiles/_cargo-build_crate
  COMMAND = cd $S/build && $CMAKE -E make_directory copied && $CMAKE -E copy_if_different crate.o copied/crate.o
build _cargo-build_crate: phony CMakeFiles/_cargo-build_crate CMakeFiles/_cargo-build_crate.util
build main.o: cc ../main.c
build app: link main.o copied/crate.o | sub/archives.rsp sub/T.stamp _cargo-build_crate
EOF
  cd "$S/build"
  export NN_INNER_LOG=$S/inner.log; : > "$NN_INNER_LOG"
  if nix-ninja -j 3 app > "$S/outer.log" 2>&1 && ./app >> "$S/outer.log" 2>&1; then
    # The install phase's pass, then one after a declared input was edited.
    export NN_INNER_LOG=$S/inner-later.log
    nix-ninja -j 3 app > "$S/pass2.log" 2>&1 || echo "pass failed" >> "$S/pass2.log"
    echo "# edited" >> "$S/cmake/QtGnGen.cmake"
    nix-ninja -j 3 app > "$S/pass3.log" 2>&1 || echo "pass failed" >> "$S/pass3.log"
    echo 0 > "$S/rc"; else echo 1 > "$S/rc"; fi
  cd "$NIX_BUILD_TOP"
}
ep() {
  S=$1; mkdir -p "$S/tool"
  printf '#include <stdio.h>\nint main(void){ return puts("int generated(void) { return 0; }") < 0; }\n' > "$S/tool/t.c"
  printf 'cmake_minimum_required(VERSION 3.15)\nproject(t C)\nadd_executable(t t.c)\ninstall(TARGETS t)\n' > "$S/tool/CMakeLists.txt"
  printf 'int generated(void); int main(void){ return generated(); }\n' > "$S/main.c"
  cat > "$S/CMakeLists.txt" <<EOF
cmake_minimum_required(VERSION 3.15)
project(outer C)
include(ExternalProject)
ExternalProject_Add(tool PREFIX $S/build/tool SOURCE_DIR $S/tool
  CMAKE_ARGS -DCMAKE_INSTALL_PREFIX=$S/build/tool $EP_ARGS)
add_custom_command(OUTPUT gen.c COMMAND $S/build/tool/bin/t > gen.c DEPENDS tool)
add_executable(app main.c gen.c)
EOF
  export NN_INNER_LOG=$S/inner.log; : > "$NN_INNER_LOG"
  if $CMAKE -GNinja -S "$S" -B "$S/build" > "$S/outer.log" 2>&1 && : > "$NN_INNER_LOG" && cd "$S/build" \
     && nix-ninja -j 3 all >> "$S/outer.log" 2>&1 && ./app \
     && NIX_NINJA_MATERIALIZE_ALL=1 nix-ninja -j 3 all > "$S/pass2.log" 2>&1 && ./app; then
    echo 0 > "$S/rc"; else echo 1 > "$S/rc"; fi
  cd "$NIX_BUILD_TOP"
}
# Two local edges in a row, each writing what it declares, and passes that
# stop between them and inside the second. The second waits for the task t.o
# too, so breaking t.c stops a pass where only the first ran. t.o names no
# local edge: one carrying p1 would change with it and hide the case.
chain() {
  S=$1; mkdir -p "$S/build"; cd "$S/build"
  echo 1 > ../p.src; echo 'int t;' > ../t.c; cp -p ../t.c ../t.good
  cat > build.ninja <<'EOF'
rule cargo
  command = cargo build $in_copy $out
rule cc
  command = gcc -c $in -o $out
build p1: cargo ../p.src
  in_copy = ../p.src
build t.o: cc ../t.c
build p2: cargo p1 | t.o
  in_copy = p1
EOF
  pass() { r=0; nix-ninja -j 3 p2 > "$S/pass$1.log" 2>&1 || r=1; echo "pass $1 rc=$r p2=$(cat p2)" >> "$S/passes.log"; }
  pass 1
  echo 2 > ../p.src; echo 'int t' > ../t.c; pass 2
  cp -p ../t.good ../t.c; pass 3
  echo 3 > ../p.src; : > ../broken; pass 4
  rm ../broken; pass 5
  pass 6
  echo 0 > "$S/rc"; cd "$NIX_BUILD_TOP"
}
mkdir -p "$NIX_BUILD_TOP/nn-bin"
# As the consumer's drop-in: `install` is a build of `all`, then CMake's own
# install script.
printf '#!%s\nnn() { NIX_NINJA_MATERIALIZE_ALL=1 "$NN_NIX_NINJA" "$@" 2>>"$NN_INNER_LOG"; }\nif [ "$*" = install ]; then nn all && exec "$CMAKE" -P cmake_install.cmake; fi\nnn "$@"\n' "$(command -v sh)" > "$NIX_BUILD_TOP/nn-bin/ninja"
printf '#!%s\nif [ "$1" = build ]; then [ "$3" = p2 ] && [ -e ../broken ] && { : > p2; exit 1; }; exec cp "$2" "$3"; fi\n[ "$RUSTFLAGS" = "-C strip=none" ] && gcc -c ../crate.c -o crate.o\n' "$(command -v sh)" > "$NIX_BUILD_TOP/nn-bin/cargo"
chmod +x "$NIX_BUILD_TOP/nn-bin/ninja" "$NIX_BUILD_TOP/nn-bin/cargo"
export PATH=$NIX_BUILD_TOP/nn-bin:$PATH
( export NIX_NINJA_NO_LOCAL_EDGES=1; arm "$NIX_BUILD_TOP/control"; ep "$NIX_BUILD_TOP/epcontrol" )
arm "$NIX_BUILD_TOP/subject"
ep "$NIX_BUILD_TOP/ep"
chain "$NIX_BUILD_TOP/chain"
( unset NN_NIX_NINJA; export PATH=$REAL_NINJA:$PATH EP_ARGS="-DCMAKE_C_COMPILER=$(command -v gcc)"; ep "$NIX_BUILD_TOP/eptask" )
SH
)
SETUP_FILE=$(mktemp -t nn-localedge-setup-XXXXXX); printf '%s\n' "$SETUP" > "$SETUP_FILE"
trap 'rm -f "$SETUP_FILE"; [ -n "${W:-}" ] && git -C "$REPO" worktree remove --force "$W" >/dev/null 2>&1; true' EXIT

EXPR="
let f = builtins.getFlake \"git+file://$FLAKE\"; sys = builtins.currentSystem; p = f.inputs.nixpkgs.legacyPackages.\${sys};
in p.stdenv.mkDerivation {
  pname = \"nn-local-edge-b\"; version = \"0\";
  requiredSystemFeatures = [ \"recursive-nix\" ];
  nativeBuildInputs = [ f.packages.\${sys}.nix-ninja f.packages.\${sys}.nix-ninja-task f.inputs.nix.packages.\${sys}.default p.patchelf p.cmake p.ninja ];
  dontUnpack = true; dontFixup = true; dontUseCmakeConfigure = true;
  setup = builtins.path { path = $SETUP_FILE; name = \"local-edge-setup.sh\"; };
  buildPhase = ''
    export NIX_CONFIG=\"extra-experimental-features = $F\"
    export NIX_NINJA_TASK=\$(command -v nix-ninja-task)
    export NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0
    export NN_NIX_NINJA=\$(command -v nix-ninja)
    export CMAKE=\$(command -v cmake)
    export REAL_NINJA=\${p.ninja}/bin
    source \$setup
  '';
  installPhase = ''
    for a in control subject epcontrol ep eptask chain; do mkdir -p \$out/\$a; cp \$NIX_BUILD_TOP/\$a/rc \$NIX_BUILD_TOP/\$a/*.log \$out/\$a/; done
  '';
}"
log=$(mktemp -t nn-localedge-XXXXXX)
echo "building the local-edge fixture on configuration B; a driver build from source can take minutes."
OUT=$(nix build --extra-experimental-features "$F" --impure --no-link --print-out-paths --cores "${NN_PROBE_CORES:-3}" --max-jobs 1 --expr "$EXPR" 2>"$log")
if [ $? -ne 0 ] || [ -z "$OUT" ]; then
  echo "NO ANSWER: the derivation did not build, so NOTHING WAS MEASURED. Tail:"; tail -20 "$log" | sed 's/^/  /'; rm -f "$log"; exit 2
fi
rm -f "$log"
S=$OUT/subject; C=$OUT/control
rc=$(cat "$S/rc"); crc=$(cat "$C/rc")
count() { local n; n=$(command grep -c "$1" "$2"); echo "${n:-0}"; }
ran=$(count '^nix-ninja: ran local edge ' "$S/outer.log")
ran_gn=$(count '^nix-ninja: ran local edge sub/archives\.rsp (gn generator)$' "$S/outer.log")
ran_nn=$(count '^nix-ninja: ran local edge sub/T\.stamp (nested ninja)$' "$S/outer.log")
ran_cargo=$(count '^nix-ninja: ran local edge CMakeFiles/_cargo-build_crate (cargo build)$' "$S/outer.log")
width=$(command grep -o '^nix-ninja: local edge width [0-9]* (-j 1 on the command line)$' "$S/inner.log" | command grep -o 'width [0-9]*')
inner_tasks=$(command grep -o '^nix-ninja-stats {"tasks":[0-9]*' "$S/inner.log" | command grep -o '[0-9]*$')
ok=$(count '^local edge ok$' "$S/outer.log")
cran=$(count '^nix-ninja: ran local edge ' "$C/outer.log")
echo "subject: rc=$rc ran=$ran (gn $ran_gn, nested $ran_nn, cargo $ran_cargo) inner tasks=${inner_tasks:-none} ${width:-no width line} app=$ok"
echo "control: rc=$crc ran=$cran ($(command grep -m1 -E 'ABORTED|FAILED' "$C/outer.log" | cut -c1-120))"
E=$OUT/ep; erc=$(cat "$E/rc"); ecrc=$(cat "$OUT/epcontrol/rc")
eran=$(count '^nix-ninja: ran local edge .* (ExternalProject step)$' "$E/outer.log")
ecompile=$(command grep -o '^nix-ninja-stats {"tasks":[0-9]*' "$E/inner.log" | command grep -o '[0-9]*$' | sort -n | tail -1)
echo "ExternalProject: rc=$erc steps run here=$eran, most tasks in one inner run=${ecompile:-none}; control: rc=$ecrc ($(command grep -m1 -E 'ABORTED|FAILED' "$OUT/epcontrol/outer.log" | cut -c1-120))"
ekept=$(count '^nix-ninja: kept local edge .* (ExternalProject step)' "$E/pass2.log")
eagain=$(count '^nix-ninja: ran local edge ' "$E/pass2.log")
eclean=$(count '^nix-ninja: later-pass reused [1-9][0-9]* task(s), derived 0 fresh, 0 fallback, 0 stale: ;' "$E/pass2.log")
echo "ExternalProject, second pass: kept=$ekept ran=$eagain clean=$eclean"
if [ "$ekept" != "$eran" ] || [ "$eagain" != 0 ] || [ "$eclean" != 1 ]; then
  echo "FAIL: ExternalProject, second pass (configuration B); log tail:"; tail -15 "$E/pass2.log" 2>/dev/null | sed 's/^/  /'; exit 1
fi
k2=$(count '^nix-ninja: kept local edge ' "$S/pass2.log"); r2=$(count '^nix-ninja: ran local edge ' "$S/pass2.log")
r2c=$(count '^nix-ninja: ran local edge CMakeFiles/_cargo-build_crate ' "$S/pass2.log")
r3=$(count '^nix-ninja: ran local edge ' "$S/pass3.log"); bad=$(cat "$S/pass2.log" "$S/pass3.log" | command grep -c '^pass failed')
echo "later passes: unchanged kept=$k2 ran=$r2 (crate $r2c); script edited ran=$r3; failed=$bad"
if [ "$k2" != 1 ] || [ "$r2" != 2 ] || [ "$r2c" != 1 ] || [ "$r3" != 3 ] || [ "$bad" != 0 ]; then
  echo "FAIL: later passes (configuration B); log tails:"; tail -12 "$S/pass2.log" "$S/pass3.log" 2>/dev/null | sed 's/^/  /'; exit 1
fi
if [ "$erc" != 0 ] || [ "$eran" -lt 3 ] || [ "${ecompile:-0}" -lt 2 ] || [ "$ecrc" != 1 ]; then
  echo "FAIL: ExternalProject (configuration B); outer log tail:"; tail -15 "$E/outer.log" | sed 's/^/  /'; exit 1
fi
H=$OUT/chain
echo "stopped passes: $(tr '\n' ';' < "$H/passes.log") last pass kept=$(count '^nix-ninja: kept local edge ' "$H/pass6.log")"
if [ "$(cat "$H/passes.log")" != "pass 1 rc=0 p2=1
pass 2 rc=1 p2=1
pass 3 rc=0 p2=2
pass 4 rc=1 p2=
pass 5 rc=0 p2=3
pass 6 rc=0 p2=3" ] || [ "$(count '^nix-ninja: kept local edge ' "$H/pass6.log")" != 2 ]; then
  echo "FAIL: a pass after a stopped one (configuration B); the local edges of passes 2 to 6:"
  command grep -E '^nix-ninja: (ran|kept|running) local edge|ABORTED' "$H"/pass[2-6].log | sed 's/^.*chain\//  /'; exit 1
fi
T=$OUT/eptask; trc=$(cat "$T/rc"); tran=$(count '^nix-ninja: ran local edge ' "$T/outer.log")
echo "ExternalProject as tasks: rc=$trc steps run here=$tran"
if [ "$trc" != 0 ] || [ "$tran" != 0 ]; then
  echo "FAIL: ExternalProject as tasks (configuration B); outer log tail:"; tail -15 "$T/outer.log" | sed 's/^/  /'; exit 1
fi
if [ "$rc" = 0 ] && [ "$ok" = 1 ] && [ "$ran" = 3 ] && [ "$ran_gn" = 1 ] && [ "$ran_nn" = 1 ] && [ "$ran_cargo" = 1 ] \
   && [ "${inner_tasks:-0}" = 4 ] && [ "$width" = "width 3" ] && [ "$crc" = 1 ] && [ "$cran" = 0 ]; then
  echo "PASS: the three local edges ran in the build dir, the inner driver derived its four tasks at width 3 over -j1, the app linked the inner archive and the crate, the ExternalProject built through the inner driver and as tasks, and both controls failed (configuration B)"; exit 0
fi
echo "FAIL: local edge (configuration B); subject outer log tail:"; tail -12 "$S/outer.log" | sed 's/^/  /'
echo "  inner log tail:"; tail -6 "$S/inner.log" | sed 's/^/  /'
exit 1
