#!/usr/bin/env bash
# Does Cargo.lock record the version every workspace member's manifest now says?
#
# A workspace member inherits \`version.workspace = true\`, so a version bump in
# \`Cargo.toml\` edits a version that \`Cargo.lock\` also records. The crane build
# passes \`--locked\`, so the lock's disagreement is not a warning: it refuses the
# build. MEASURED 2026-12-30: the 0.3.0 release commit bumped the manifest alone,
# CI's lint and packages-arm legs both died on
#   error: cannot update the lock file ... because --locked was passed
# and the release was tagged before those results were read.
#
# READ AS TEXT, NOT THROUGH CARGO: the published copy runs in CI's gates job,
# which has no cargo on PATH, and a NO ANSWER there would be scored as a fail.
# The question is one comparison per member, so it needs no build system.
#
# WHAT THIS DOES NOT COVER: whether the lock is internally valid. MEASURED
# 2026-12-30, by this gate's own author: a blanket rewrite of the lock set two
# third-party crates (cpufeatures, fiat-crypto, both genuinely 0.3.0) to a
# version no manifest names, and this gate said PASS because neither is a
# workspace member. `cargo metadata --locked` refused it in one line. That check
# belongs to the lint leg, which builds under `--locked`; this one is the cheap
# early reading of the half a version bump edits.
#
#   PASS       every member's lock entry equals the version its manifest says
#   FAIL       a lock entry disagrees, which --locked turns into a dead build
#   NO ANSWER  the manifest or the lock cannot be read
set -uo pipefail
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
[ -f "$REPO/Cargo.toml" ] || { echo "NO ANSWER: no Cargo.toml above $0"; exit 2; }
cd "$REPO" || exit 2
python3 -P - <<'PY'
import glob, re, sys

def version_of(path):
    """The version this manifest gives its package, inherited or literal."""
    text = open(path, encoding='utf-8', errors='replace').read()
    m = re.search(r'^\[package\]$(.*?)(?=^\[|\Z)', text, re.M | re.S)
    if not m:
        return None, None
    pkg = m.group(1)
    name = re.search(r'^name\s*=\s*"([^"]+)"', pkg, re.M)
    if not name:
        return None, None
    if re.search(r'^version\.workspace\s*=\s*true', pkg, re.M):
        root = open('Cargo.toml', encoding='utf-8', errors='replace').read()
        ws = re.search(r'^\[workspace\.package\]$(.*?)(?=^\[|\Z)', root, re.M | re.S)
        v = re.search(r'^version\s*=\s*"([^"]+)"', ws.group(1), re.M) if ws else None
        return name.group(1), v.group(1) if v else None
    v = re.search(r'^version\s*=\s*"([^"]+)"', pkg, re.M)
    return name.group(1), v.group(1) if v else None

try:
    lock = open('Cargo.lock', encoding='utf-8', errors='replace').read()
except OSError:
    print('NO ANSWER: no Cargo.lock to compare against')
    sys.exit(2)

locked = dict(re.findall(r'^name = "([^"]+)"\nversion = "([^"]+)"', lock, re.M))
members = ['Cargo.toml'] + sorted(glob.glob('crates/*/Cargo.toml')) + ['vendor-n2/Cargo.toml']
bad, compared = [], 0
for path in members:
    try:
        name, want = version_of(path)
    except OSError:
        continue
    if not name or not want:
        continue
    got = locked.get(name)
    if got is None:
        # A member the lock does not carry is outside this question: a path
        # dependency with no registry entry is still locked, so this is rare.
        continue
    compared += 1
    if got != want:
        bad.append(f'{name}: manifest {want}, Cargo.lock {got}')
if bad:
    print('FAIL: Cargo.lock disagrees with the manifest, and the builders pass --locked:')
    for b in bad:
        print('  ' + b)
    print('  fix it here: cargo update --workspace --offline')
    sys.exit(1)
print(f'PASS: Cargo.lock records the manifest version for {compared} member(s)')
PY
rc=$?
case $rc in
  0|1|2) exit $rc ;;
  *) echo "NO ANSWER: the comparison itself failed (rc $rc)"; exit 2 ;;
esac
