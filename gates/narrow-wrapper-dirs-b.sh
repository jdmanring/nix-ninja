#!/usr/bin/env bash
# Does narrowing look where the compiler wrapper looks? Configuration B (local
# mode inside recursive-nix), NIX_NINJA_NARROW_COMPILE_INPUTS=1.
#
# The wrapper gives the compiler one `-isystem` for each build input through
# NIX_CFLAGS_COMPILE, and none of them is on the ninja command line. A header
# found only there can include a file of the package being built: a library
# header that includes the configuration its user generates. A walk that
# searches the command line's directories alone never opens the library's
# header, never reaches the generated one, and drops it from the compile.
#
# Fixture: a build input ships `include/dep.h`, which includes `made.h`; the
# package generates `made.h` and an unread `unused.h`, and `use.c` includes
# only <dep.h>. Three drives of `use.o`, each from no state:
#   head, switch off   carries both generated headers and builds
#   base, switch on    FAILS: made.h was dropped and the compiler says so
#                      (control: the fixture holds the defect)
#   head, switch on    carries made.h, not unused.h, builds use.o, and counts
#                      one compile walked, one input dropped, none kept whole
# The last clause is what keeps a compile kept whole from reading as a pass.
#
# Usage:  narrow-wrapper-dirs-b.sh [BASE_REV]   (default: the last revision
#   whose walk searched the command line's directories alone). The head side
#   is the working tree.
set -uo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
REPO=$ROOT
[ -f "$REPO/crates/nix-ninja-task/src/main.rs" ] || { echo "NO ANSWER: $REPO is not the nix-ninja tree"; exit 2; }
INNER="$HERE/narrow-wrapper-dirs-b-inner.sh"
[ -r "$INNER" ] || { echo "NO ANSWER: inner script missing at $INNER"; exit 2; }
BASE_REV=${1:-47a145173b73d42b9d995164f722cdd72fabefcb}

b(){ nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@" 2>/dev/null | tail -1; }
BASE_FULL=$(git -C "$REPO" rev-parse --verify --quiet "$BASE_REV^{commit}") \
  || { echo "NO ANSWER: $BASE_REV is no commit of $REPO"; exit 2; }
NN_BASE=$(b "git+file://$REPO?rev=$BASE_FULL#nix-ninja")
[ -x "$NN_BASE/bin/nix-ninja" ] || { echo "NO ANSWER: the base driver did not build"; exit 2; }
# git+file, never a path ref: a path ref sweeps untracked files into the
# driver src and builds a driver no consumer builds. Dirty TRACKED files are
# included, so the head side is the working tree as committed or staged.
NN_HEAD=$(b "git+file://$REPO#nix-ninja")
[ -x "$NN_HEAD/bin/nix-ninja" ] || { echo "NO ANSWER: the head driver did not build"; exit 2; }
[ "$NN_BASE" = "$NN_HEAD" ] && { echo "NO ANSWER: base and head are one driver"; exit 2; }
echo "base $BASE_REV  $NN_BASE"
echo "head working tree  $NN_HEAD"

EXPR="
let
  f = builtins.getFlake \"git+file://$REPO\";
  sys = builtins.currentSystem;
  p = f.inputs.nixpkgs.legacyPackages.\${sys};
  dep = p.runCommand \"nn-wrapper-dirs-dep\" { } ''
    mkdir -p \$out/include
    printf '#include \"made.h\"\n#define DEP MADE\n' > \$out/include/dep.h
  '';
in p.stdenv.mkDerivation {
  name = \"nn-narrow-wrapper-dirs-b\";
  dontUnpack = true;
  requiredSystemFeatures = [ \"recursive-nix\" ];
  NN_BASE = \"$NN_BASE/bin/nix-ninja\";
  NN_HEAD = \"$NN_HEAD/bin/nix-ninja\";
  NN_DEP = \"\${dep}\";
  buildInputs = [ dep ];
  nativeBuildInputs = [
    (builtins.storePath \"$NN_BASE\")
    (builtins.storePath \"$NN_HEAD\")
    f.packages.\${sys}.nix-ninja-task
    f.inputs.nix.packages.\${sys}.default
    p.gcc p.coreutils p.gnused p.gnugrep p.gawk p.bash
  ];
  buildPhase = builtins.readFile $INNER;
  installPhase = \"true\";
  dontFixup = true;
}"

log=$(mktemp -t nn-narrowwrap-XXXXXX)
OUT=$(nix build --extra-experimental-features "$F" --impure --no-link --print-out-paths --expr "$EXPR" 2>"$log")
rc=$?
if [ $rc -ne 0 ] || [ -z "$OUT" ]; then
  echo "NO ANSWER: the derivation did not build, so nothing was measured. Its tail:"
  tail -25 "$log" | sed 's/^/  /'
  exit 2
fi
rm -f "$log"
cat "$OUT/verdict"
case "$(awk '/^VERDICT/{print $2}' "$OUT/verdict")" in
  WALKED)     echo "PASS: a header found only in the wrapper's directories is walked on B, the generated header it includes stays in the narrowed compile, and the base drops it and fails"; exit 0 ;;
  NOT-WALKED) echo "FAIL: with the switch on the compile lost the header a wrapper directory's header includes"; exit 1 ;;
  KEPT-WHOLE) echo "FAIL: the compile kept the header only by not being narrowed"; exit 1 ;;
  *)          echo "NO ANSWER"; exit 2 ;;
esac
