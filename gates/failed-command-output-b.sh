#!/usr/bin/env bash
# What a failed command printed reaches a `-v` run whole, on configuration B.
#
# CMake learns some answers from a compile that must fail: the processor's
# name from an #error. Nix's error quotes the last 25 lines of a step, so
# a longer output lost its first lines, where the answer is.
#
# Three steps, each run under `-v` and under real ninja:
#   long    a step prints `one passed` and succeeds; one that needs it prints
#           `answer` and 60 lines and fails. stdout holds all of it, as ninja's
#   short   prints 2 lines and fails. Nix's quote holds them, and no second
#           run is made: stdout holds nothing
#   quiet   `long` without -v: stdout holds nothing
# PASS: all three. The control, NN_PROBE_REV=8f616d7 (0.2.0-dev.173), fails `long`.
#   NN_PROBE_REV=<rev>   build driver and task binary from that revision
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
FLAKE="git+file://${NN_GATE_SRC:-$REPO}?shallow=1"
[ -n "${NN_PROBE_REV:-}" ] && FLAKE="git+file://$REPO?rev=$(git -C "$REPO" rev-parse "$NN_PROBE_REV")" \
  && echo "driver and task binary from $NN_PROBE_REV"

EXPR="
let f = builtins.getFlake \"$FLAKE\"; sys = builtins.currentSystem; p = f.inputs.nixpkgs.legacyPackages.\${sys};
in p.stdenv.mkDerivation {
  pname = \"nn-failed-command-output-b\"; version = \"0\";
  requiredSystemFeatures = [ \"recursive-nix\" ];
  nativeBuildInputs = [ f.packages.\${sys}.nix-ninja f.packages.\${sys}.nix-ninja-task f.inputs.nix.packages.\${sys}.default p.patchelf p.ninja ];
  dontUnpack = true; dontFixup = true;
  buildPhase = ''
    export NIX_CONFIG=\"extra-experimental-features = $F\"
    mkdir w; cd w
    cat > build.ninja <<'N'
rule r
  command = \$c
build first: r
  c = echo one passed; touch first
build long: r first
  c = echo answer; for i in \$\$(seq 60); do echo line \$\$i; done; exit 3
build short: r
  c = echo answer; echo why; exit 3
N
    mkdir -p \$out
    for n in ninja nix-ninja; do for t in long short; do
      rm -f first; \$n -v \$t > \$out/\$n-\$t.out 2> \$out/\$n-\$t.err && echo \"\$n \$t passed\" >> \$out/wrong
    done; done
    nix-ninja long > \$out/quiet.out 2> \$out/quiet.err && echo quiet passed >> \$out/wrong
    true
  '';
  installPhase = \"true\";
}"
log=$(mktemp -t nn-failed-output-XXXXXX)
OUT=$(nix build --extra-experimental-features "$F" --impure --no-link --print-out-paths --cores "${NN_PROBE_CORES:-2}" --max-jobs 1 --expr "$EXPR" 2>"$log")
if [ $? -ne 0 ] || [ -z "$OUT" ]; then
  echo "NO ANSWER: the fixture did not build. Tail:"; tail -20 "$log" | sed 's/^/  /'; exit 2
fi
rm -f "$log"
[ ! -e "$OUT/wrong" ] || { echo "NO ANSWER: a step that must fail did not: $(cat "$OUT/wrong")"; exit 2; }
want() { grep -xE 'one passed|answer|why|line [0-9]+' "$1"; }
[ "$(want "$OUT/ninja-long.out" | wc -l)" = 62 ] || { echo "NO ANSWER: ninja's own output is not the 62 lines expected"; exit 2; }
bad=0
got=$(want "$OUT/nix-ninja-long.out")
[ "$(sort <<<"$got")" = "$(want "$OUT/ninja-long.out" | sort)" ] || { echo "long: $(grep -c . <<<"$got") of ninja's 62 lines on stdout"; bad=1; }
grep -q '> answer$' "$OUT/nix-ninja-short.err" || { echo "short: the quoted error lacks the answer"; bad=1; }
for f in nix-ninja-short quiet; do [ ! -s "$OUT/$f.out" ] || { echo "$f: stdout is not empty: $(head -1 "$OUT/$f.out")"; bad=1; }; done
[ $bad = 0 ] && { echo "PASS: a failed command's output reaches a -v run whole, once, and a short one costs no second run (configuration B)"; exit 0; }
echo "FAIL: a -v run does not hold what the failed command printed (configuration B)"; exit 1
