#!/usr/bin/env bash
# MESON'S POSTCONF SCRIPTS READ THE COMPILATION DATABASE THE DRIVER WRITES.
#
# `meson setup` runs `$NINJA -t compdb` and writes compile_commands.json
# before any postconf script runs. Nix's own meson build reads that file in
# one (clean_compdb.py), so a driver that printed nothing there failed the
# configure; the nix example blanked the script to get past it. This gate
# configures a package whose postconf script requires an entry for main.cpp,
# through mkMesonPackage's own configure (NINJA is the driver there).
#
# Configuration C (DRV mode): needs a builder-rpc-v0 daemon. Minutes cold.
#   PASS    the package builds and its configure saw main.cpp in the database
#   FAIL    the configure failed naming the postconf check, or the build
#           failed some other way (read the log tail it prints)
# NN_GATE_REV=<rev> takes the helper and driver from that revision (default
# HEAD). Control: dbb57b2, the parent of the compdb subtool, FAILs.
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
REV=$(git -C "$REPO" rev-parse --verify "${NN_GATE_REV:-HEAD}^{commit}") || { echo "NO ANSWER: no revision ${NN_GATE_REV:-HEAD}"; exit 2; }
FLAKE="git+file://$REPO?rev=$REV"
D=$(mktemp -d -t nn-compdb-XXXXXX)
trap '[ "${KEEP:-}" = 1 ] || rm -rf "$D" || true' EXIT
mkdir -p "$D/src"
cat > "$D/src/meson.build" <<'EOF'
project('nn-compdb-postconf', 'cpp')
meson.add_postconf_script(find_program('sh'), meson.current_source_dir() / 'check.sh',
  meson.global_build_root() / 'compile_commands.json')
executable('hello', 'main.cpp')
EOF
cat > "$D/src/check.sh" <<'EOF'
if grep -q '"file": *"[^"]*main\.cpp"' "$1"; then exit 0; fi
echo "nn-compdb-check: no entry for main.cpp in $1"; exit 1
EOF
printf '#include <cstdio>\nint main() { std::puts("hi"); }\n' > "$D/src/main.cpp"

echo "helper and driver from $REV"
log=$(nix build --extra-experimental-features "$F" --no-link --print-out-paths --impure --expr \
  "let f = builtins.getFlake \"$FLAKE\";
  pkgs = import f.inputs.nixpkgs { system = builtins.currentSystem; overlays = [ f.overlays.internal ]; };
  in pkgs.mkMesonPackage { name = \"nn-compdb-postconf\"; src = $D/src; target = \"hello\"; }" 2>&1)
rc=$?
if [ $rc -eq 0 ]; then
  echo "PASS: meson's postconf script found main.cpp in the compilation database the driver wrote"
  exit 0
fi
case "$log" in
  *"nn-compdb-check: no entry for main.cpp"*)
    echo "FAIL: the configure's compilation database had no entry for main.cpp" ;;
  *) echo "FAIL: the build failed (rc=$rc) before or after the postconf check:"
     printf '%s\n' "$log" | tail -8 ;;
esac
exit 1
