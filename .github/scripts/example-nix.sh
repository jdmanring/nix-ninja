#!/usr/bin/env bash
# Builds example-nix in a store of its own with the pinned Nix, then runs the
# result. Usage: example-nix.sh STORE_DIR
set -euo pipefail
store=${1:?usage: example-nix.sh STORE_DIR}
cd "$(dirname "$0")/../.."
features='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
nix=$(nix build --extra-experimental-features "$features" --no-link --print-out-paths \
  --inputs-from . nix#nix-cli)/bin/nix
mkdir -p "$store.conf"
cat > "$store.conf/nix.conf" <<CONF
experimental-features = $features
extra-system-features = builder-rpc-v0 recursive-nix
sandbox = true
max-jobs = auto
require-sigs = false
substituters = ${SUBSTITUTERS:-https://cache.nixos.org}
CONF
in_store() { NIX_CONF_DIR="$store.conf" NIX_USER_CONF_FILES='' "$nix" --store "$store" "$@"; }
out=$(in_store build --no-link --print-out-paths --print-build-logs .#legacyPackages.x86_64-linux.example-nix)
echo "built $out"
in_store shell "$out" --command "$out/src/nix/nix" --version
