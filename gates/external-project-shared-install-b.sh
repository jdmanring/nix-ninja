#!/usr/bin/env bash
# SEVERAL EXTERNALPROJECTS INSTALL INTO ONE DIRECTORY, AND A LATER STEP READS
# ALL OF THEM, on configuration B (the consumer's route).
#
# curl-impersonate 2.1.1 (consumer nixpkgs a349d4b3, 2026-12-12): boringssl,
# zstd, ngtcp2 and the rest install into one `deps/install`, and curl's
# configure step died `OpenSSL::SSL ... target was not found` with zstd read
# as older than 1.0. Its task carried `deps/install` as ONE store tree
# holding ngtcp2's install alone: no install step reads the tree, so each
# step's output holds only its own files, and the newest registration
# replaced the others (`tree_heads_after`).
#
# Fixture: projects a and b each install one file into a shared INSTALL_DIR
# through a real Ninja sub-build (`cmake --build <BINARY_DIR> --target
# install`, the curl shape), and project c, DEPENDS a b, copies both files
# out in its build step. Scored on the bytes c produced.
#
# The same directory also holds a file the package put there before ninja
# ran (nixpkgs builds curl-impersonate's libidn2 with make into
# `deps/install`), and c copies it too, with the implicit-input blanket off
# as on the real graph: curl's build step then failed
# `deps/install/lib/libidn2.a ... missing` (`files_left_in_trees`).
#   PASS       all three files reach c's build step
#   FAIL       c's build step failed or produced fewer
#   NO ANSWER  the derivation did not build, or configure failed
#   NN_PROBE_REV=<rev>   driver and task binary from that revision. Controls:
#                        2793c6a FAILS on a.txt (one writer's tree);
#                        56e1d53 FAILS on pre.txt (configure-left file)
set -u
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
T=$(mktemp -d "${TMPDIR:-/tmp}/nn-epshared-XXXXXX")
FLAKE=$REPO
trap 'rm -rf "$T"' EXIT
if [ -n "${NN_PROBE_REV:-}" ]; then
  git -C "$REPO" worktree add -q --detach "$T/wt" "$NN_PROBE_REV" || exit 2
  trap 'git -C "$REPO" worktree remove --force "$T/wt" >/dev/null 2>&1; rm -rf "$T"' EXIT
  FLAKE=$T/wt; echo "driver and task binary from $NN_PROBE_REV"
fi
for n in a b; do
  mkdir -p "$T/$n"
  printf 'cmake_minimum_required(VERSION 3.20)\nproject(%s NONE)\ninstall(FILES %s.txt DESTINATION share)\n' "$n" "$n" > "$T/$n/CMakeLists.txt"
  printf 'from-%s\n' "$n" > "$T/$n/$n.txt"
done
# c reads the shared dir by a glob from its binary dir, naming no file on
# any command line: curl's build step reads libidn2.a from inside its own
# ninja graph, and a named path reaches a task by the command-line route
# instead (the first form of this fixture copied each file by name and
# passed at 56e1d53, with the blanket off).
printf 'cat ../../../deps/install/share/*.txt > ../../../seen-all.txt\n' > "$T/collect.sh"
cat > "$T/CMakeLists.txt" <<'EOF'
cmake_minimum_required(VERSION 3.20)
project(ep NONE)
include(ExternalProject)
set(INST ${CMAKE_BINARY_DIR}/deps/install)
set(ARCHIVE_a "@ARCHIVE_a@")
set(ARCHIVE_b "@ARCHIVE_b@")
foreach(n a b)
  ExternalProject_Add(${n}
    URL "file://${ARCHIVE_${n}}"
    SOURCE_DIR ${CMAKE_BINARY_DIR}/deps/src/${n}
    BINARY_DIR ${CMAKE_BINARY_DIR}/deps/build/${n}
    INSTALL_DIR ${INST}
    CONFIGURE_COMMAND ${CMAKE_COMMAND} -GNinja -DCMAKE_INSTALL_PREFIX=<INSTALL_DIR> -S <SOURCE_DIR> -B <BINARY_DIR>
    BUILD_COMMAND ${CMAKE_COMMAND} --build <BINARY_DIR>
    INSTALL_COMMAND ${CMAKE_COMMAND} --build <BINARY_DIR> --target install
  )
endforeach()
ExternalProject_Add(c
  DEPENDS a b
  DOWNLOAD_COMMAND ""
  SOURCE_DIR ${CMAKE_BINARY_DIR}/deps/src/c
  CONFIGURE_COMMAND ""
  BUILD_COMMAND sh ${CMAKE_SOURCE_DIR}/collect.sh
  BUILD_BYPRODUCTS ${CMAKE_BINARY_DIR}/seen-all.txt
  INSTALL_COMMAND ""
)
EOF
EXPR="
let f = builtins.getFlake \"git+file://$FLAKE\"; sys = builtins.currentSystem; p = f.inputs.nixpkgs.legacyPackages.\${sys};
  tarOf = n: dir: p.runCommand \"\${n}-1.0.tar.gz\" { nativeBuildInputs = [ p.gnutar p.gzip ]; } ''
    mkdir \${n}-1.0; cp -r \${dir}/. \${n}-1.0/
    tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -cf - \${n}-1.0 | gzip -n > \$out
  '';
  arA = tarOf \"a\" (builtins.path { path = $T/a; name = \"a-src\"; });
  arB = tarOf \"b\" (builtins.path { path = $T/b; name = \"b-src\"; });
  cmakelists = builtins.path { path = $T/CMakeLists.txt; name = \"CMakeLists.txt\"; };
  collect = builtins.path { path = $T/collect.sh; name = \"collect.sh\"; };
in p.stdenv.mkDerivation {
  pname = \"nn-external-project-shared-install-b\"; version = \"0\";
  requiredSystemFeatures = [ \"recursive-nix\" ];
  nativeBuildInputs = [ f.packages.\${sys}.nix-ninja f.packages.\${sys}.nix-ninja-task f.inputs.nix.packages.\${sys}.default p.patchelf p.cmake p.ninja ];
  dontUnpack = true; dontFixup = true; dontUseCmakeConfigure = true; dontUseNinjaBuild = true;
  buildPhase = ''
    export NIX_CONFIG=\"extra-experimental-features = $F\"
    export NIX_NINJA_TASK=\$(command -v nix-ninja-task)
    S=\$NIX_BUILD_TOP/source; mkdir -p \$S/build
    sed -e \"s|@ARCHIVE_a@|\${arA}|\" -e \"s|@ARCHIVE_b@|\${arB}|\" \${cmakelists} > \$S/CMakeLists.txt; cp \${collect} \$S/collect.sh
    cd \$S/build
    # A file the package puts in the shared dir before ninja runs (nixpkgs
    # builds libidn2 there with make), with the blanket off as on the real
    # graph (2078 build-dir files against 512).
    mkdir -p deps/install/share; echo from-pre > deps/install/share/pre.txt
    export NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0
    if ! cmake -G Ninja .. > \$NIX_BUILD_TOP/configure.log 2>&1; then echo configure-failed > \$NIX_BUILD_TOP/verdict
    elif nix-ninja seen-all.txt > \$NIX_BUILD_TOP/build.log 2>&1; then echo built > \$NIX_BUILD_TOP/verdict
    else echo failed > \$NIX_BUILD_TOP/verdict; fi
    cat seen-all.txt > \$NIX_BUILD_TOP/seen 2>/dev/null || true
  '';
  installPhase = ''mkdir -p \$out; cd \$NIX_BUILD_TOP; cp verdict configure.log build.log seen \$out/'';
}"
echo "building three ExternalProjects on configuration B; a driver build from source can take minutes."
OUT=$(nix build --extra-experimental-features "$F" --impure --no-link --print-out-paths --cores "${NN_PROBE_CORES:-2}" --max-jobs 1 --expr "$EXPR" 2>"$T/nix.log")
if [ $? -ne 0 ] || [ -z "$OUT" ]; then
  echo "NO ANSWER: the derivation did not build, so nothing was measured. Tail:"; tail -20 "$T/nix.log" | sed 's/^/  /'; exit 2
fi
verdict=$(cat "$OUT/verdict"); seen=$(tr '\n' ' ' < "$OUT/seen")
echo "output: $OUT"
echo "verdict=$verdict seen='$seen'"
echo "tree_sibling_readers: $(command grep -ao '"tree_sibling_readers":[0-9]*' "$OUT/build.log" | cut -d: -f2 | paste -sd+ - || true) (absent before the counter landed)"
[ "$verdict" = configure-failed ] && { echo "NO ANSWER: cmake configure failed inside the derivation"; tail -5 "$OUT/configure.log" | sed 's/^/  /'; exit 2; }
if [ "$verdict" = built ] && [ "$seen" = "from-a from-b from-pre " ]; then
  echo "PASS: every ExternalProject's install reaches a later step that reads the shared install dir"; exit 0
fi
command grep -aE 'ABORTED|FAILED|Error copying|No such file' "$OUT/build.log" | head -4 | sed 's/^/  /'
echo "FAIL: a later step saw only part of the shared install dir"
exit 1
