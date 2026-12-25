#!/usr/bin/env bash
# DOES NIX_NINJA_NARROW_COMPILE_INPUTS NARROW A REAL COMPILE ON THE CONSUMER'S
# ROUTE, AND DOES THE NARROWED COMPILE STILL BUILD? Configuration B (local mode
# inside recursive-nix). The unit tests in tests/narrow_compile_inputs.rs call
# the narrowing directly; this drives the driver, so the call site after the
# discovery merge is what it tests.
#
# Fixture: `use.c` includes the generated `used.h`; the same generator edge
# also writes `unused.h`, and a second edge writes `other.h`; the compile names
# all three order-only. Three drives of `use.o`, each from no state:
#   head, switch off   carries all three            (the fixture can show a drop)
#   base, switch on    carries all three            (control: the break is in
#                                                    the subject, not the knob)
#   head, switch on    carries used.h only, and the drive builds use.o
# PASS needs all three, and a fourth drive, head with the switch on, of the
# program linked from use.o by a link that writes a depfile: the driver's
# count must read one compile walked and none kept whole. A drive that fails
# to build use.o records nothing and reads NO ANSWER, never a pass.
#
# Usage:  narrow-compile-inputs-b.sh [BASE_REV]   (default: the last revision
#   without the switch, 4fd1c24). The head side is the working tree.
set -uo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
REPO=$ROOT
[ -f "$REPO/crates/nix-ninja-task/src/main.rs" ] || { echo "NO ANSWER: $REPO is not the nix-ninja tree"; exit 2; }
INNER="$HERE/narrow-compile-inputs-b-inner.sh"
[ -r "$INNER" ] || { echo "NO ANSWER: inner script missing at $INNER"; exit 2; }
BASE_REV=${1:-4fd1c24af2caabb1b0a30d8f0400b687fd23e086}

b(){ nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@" 2>/dev/null | tail -1; }
NN_BASE=$(b "git+file://$REPO?rev=$(git -C "$REPO" rev-parse "$BASE_REV")#nix-ninja")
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
in p.stdenv.mkDerivation {
  name = \"nn-narrow-compile-inputs-b\";
  dontUnpack = true;
  requiredSystemFeatures = [ \"recursive-nix\" ];
  NN_BASE = \"$NN_BASE/bin/nix-ninja\";
  NN_HEAD = \"$NN_HEAD/bin/nix-ninja\";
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

log=$(mktemp -t nn-narrowb-XXXXXX)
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
  NARROWED)     echo "PASS: the switch drops the unread generated headers and their producer from a real compile on B, the compile builds, and the switch-off and base drives carry them"; exit 0 ;;
  NOT-NARROWED) echo "FAIL: with the switch on the compile still carries a header its unit does not read"; exit 1 ;;
  BROKEN)       echo "FAIL: with the switch on the drive placed no object"; exit 1 ;;
  COUNTED-A-LINK) echo "FAIL: a link that writes a depfile was counted with the compiles"; exit 1 ;;
  *)            echo "NO ANSWER"; exit 2 ;;
esac
