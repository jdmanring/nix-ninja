#!/usr/bin/env bash
# A file MESON setup reads is empty in the cached configure tree.
#
# mkMesonPackage's useConfigureCache runs `meson setup` on a copy of the
# source whose non-build-system files are empty, so a source edit leaves the
# cached configuration alone. A package whose setup reads such a file
# (`fs.read`, a configure_file over a source) configured against the empty
# copy and built with the empty value baked in, silently. The configure
# derivation now records a checksum of every file meson lists as a build
# system file, and the ninja derivation refuses to build when one differs
# from the real source.
#
# Configuration C (DRV mode): needs a builder-rpc-v0 daemon. Minutes cold.
#   PASS    a package whose setup fs.read()s greeting.txt fails before the
#           driver runs, naming greeting.txt; example-hello-cached-configure
#           still builds
#   FAIL    the first package builds (its configuration carries the empty
#           greeting), or fails some other way, or the example fails (read
#           its log: a refusal there is a false one)
# NN_GATE_REV=<rev> takes the helper from that revision (default HEAD). At a
# revision before the check, the first package builds: that is the control.
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
REV=${NN_GATE_REV:-$(git -C "$REPO" rev-parse HEAD)}
FLAKE="git+file://$REPO?rev=$REV"
D=$(mktemp -d -t nn-cfgreads-XXXXXX)
trap '[ "${KEEP:-}" = 1 ] || rm -rf "$D" || true' EXIT
mkdir -p "$D/src"
cat > "$D/src/meson.build" <<'EOF'
project('nn-cfg-reads', 'cpp')
greeting = import('fs').read('greeting.txt').strip()
executable('hello', 'main.cpp', cpp_args : '-DGREETING="' + greeting + '"')
EOF
printf '#include <cstdio>\nint main() { std::puts(GREETING); }\n' > "$D/src/main.cpp"
printf 'Hello\n' > "$D/src/greeting.txt"

nb() { nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }

echo "helper from $REV"
log=$(nb --impure --expr "let f = builtins.getFlake \"$FLAKE\";
  pkgs = import f.inputs.nixpkgs { system = builtins.currentSystem; overlays = [ f.overlays.internal ]; };
  in pkgs.mkMesonPackage { name = \"nn-cfg-reads\"; src = $D/src; target = \"hello\"; useConfigureCache = true; }" 2>&1)
rc=$?
if [ $rc -eq 0 ]; then
  echo "FAIL: the package whose setup reads greeting.txt built; its cached configuration carries the stub's empty greeting"
  exit 1
fi
case "$log" in
  *"greeting.txt: FAILED"*"cached configuration is stale"*) ;;
  *) echo "FAIL: the build failed (rc=$rc) without naming greeting.txt as stale:"
     printf '%s\n' "$log" | tail -8; exit 1 ;;
esac

if ! nb --impure "$FLAKE#legacyPackages.x86_64-linux.example-hello-cached-configure" > "$D/ex.log" 2>&1; then
  echo "FAIL: example-hello-cached-configure did not build at $REV:"; tail -5 "$D/ex.log"; exit 1
fi
echo "PASS: a stale configure read fails the build naming greeting.txt; example-hello-cached-configure builds"
