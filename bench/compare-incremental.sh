#!/usr/bin/env bash
# Axis 1 of the comparison (docs/ROADMAP.md item 7): one source file edited,
# rebuilt by plain ninja and by the driver, wall clock and the work each did.
#
# The mechanism predicts that both rebuild one translation unit; what this
# measures is whether the driver's overhead eats that. Each side runs three
# builds: cold, a no-op rebuild, and the rebuild after the edit. The no-op is
# the control the comparison needs: a tie where neither side did any work
# must read as zero work, not as a tie.
#
# PLAIN SIDE: the subject's own CMake configured with -GNinja in a persistent
# build directory, real ninja, the toolchain of the pinned nixpkgs. Work done
# is counted from .ninja_log: ninja appends one line per command it runs, so
# the lines a build adds are the commands it ran.
#
# DRIVER SIDE: the same source through mkRecursivePackage (B: local mode
# inside recursive-nix, the consumer's configuration). An edit changes the
# package's source, so the package derivation runs again, configure included,
# and the driver inside it re-derives every task; tasks whose derivation did
# not change are already valid and are not built. Work done is counted from
# the nix log's `building '...'` lines, the instrument bench/e2e.sh uses,
# split into task builds (derivations named ninja-build or ninja-build-<file>)
# and the rest.
# Configure's try_compile probes are task builds too on this route, and CMake
# names each probe directory at random, so every configure (every edit)
# builds them afresh: on zlib 17 of the edit's 20 task builds were `cmTC_*`
# probes. A ninja shim that hands `cmTC_*` targets to real ninja never makes
# them derivations, so the record counts them apart (`probe_task_builds`,
# read from each built task's .drv) and a reader can take them out.
#
# THE TWO WALL CLOCKS DO NOT COVER THE SAME STEPS, and the record says so:
# the driver's includes the package's configure and install, which a plain
# incremental build never repeats. That is the cost of the route as the
# consumer runs it, not a defect of the harness.
#
# THE EDIT APPENDS A COMMENT. If the object comes out byte for byte the same,
# content addressing can stop the driver from relinking while ninja relinks
# anyway. Both counts are recorded; neither is adjusted.
#
# THE COMMENT CARRIES A PER-RUN NONCE. With a fixed comment a second run's
# edited source was byte for byte the first run's, so the driver built
# nothing at all and the comparison was empty. The store also keeps the
# first run's tasks, so a later run's "cold" step reuses them; the record
# says so (`notes`) rather than reading as the cost of a cold build.
#
# Usage: bench/compare-incremental.sh [out.json]
#   NN_REV      driver revision (default HEAD; by revision, never by path)
#   NN_SUBJECT  nixpkgs attribute whose .src is the subject (default zlib)
#   NN_TARGET   CMake target to build (default zlib)
#   NN_EDIT     file to edit, relative to the source root (default adler32.c)
# Exit: 0 with a record, 1 when a build failed (record diverted to .failed),
# 2 when the harness could not set up.
set -uo pipefail

REPO=$(cd "$(dirname "$0")/.." && pwd)
FEAT='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REV=$(git -C "$REPO" rev-parse "${NN_REV:-HEAD}") || exit 2
SUBJECT=${NN_SUBJECT:-zlib}
TARGET=${NN_TARGET:-zlib}
EDIT=${NN_EDIT:-adler32.c}
OUT=${1:-bench-compare-$SUBJECT-$(date +%Y%m%dT%H%M%S).json}
FLAKE="git+file://$REPO?rev=$REV"
PKGS="(import (builtins.getFlake \"$FLAKE\").inputs.nixpkgs { system = builtins.currentSystem; overlays = [ (builtins.getFlake \"$FLAKE\").overlays.internal ]; })"

pkg() {  # pkg <attribute expression over pkgs> -> out path
  nix build --extra-experimental-features "$FEAT" --impure --no-link --print-out-paths \
    --expr "let pkgs = $PKGS; in $1" 2>/dev/null | tail -1
}
now() { date +%s.%N; }
secs() { awk -v a="$1" -v b="$2" 'BEGIN{printf "%.3f", b-a}'; }

SRC=$(pkg "pkgs.$SUBJECT.src") && [ -n "$SRC" ] || { echo "NO ANSWER: $SUBJECT.src did not build" >&2; exit 2; }
CC_=$(pkg "pkgs.stdenv.cc") && CMAKE=$(pkg "pkgs.cmake") && NINJA=$(pkg "pkgs.ninja") \
  && [ -n "$CC_" ] && [ -n "$CMAKE" ] && [ -n "$NINJA" ] || { echo "NO ANSWER: toolchain did not build" >&2; exit 2; }

W=$(mktemp -d "${TMPDIR:-/tmp}/nn-compare-XXXXXX")
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$W"' EXIT
unpack() {  # unpack <dest>: the subject's source, writable
  mkdir -p "$1"
  if [ -d "$SRC" ]; then cp -r "$SRC"/. "$1"/; else tar -xf "$SRC" -C "$1" --strip-components=1; fi
  chmod -R u+w "$1"
}
NONCE=$(date +%s%N)
edit() { printf '\n/* compare-incremental edit %s */\n' "$NONCE" >> "$1/$EDIT"; }

# ---- plain ninja ----------------------------------------------------------
P=$W/plain; unpack "$P/src"
[ -f "$P/src/$EDIT" ] || { echo "NO ANSWER: $EDIT is not in $SUBJECT's source" >&2; exit 2; }
export PATH="$CC_/bin:$CMAKE/bin:$NINJA/bin:$PATH"
cmake -S "$P/src" -B "$P/build" -G Ninja -DCMAKE_BUILD_TYPE=Release >"$W/plain-configure.log" 2>&1 \
  || { echo "NO ANSWER: plain configure failed (see $W/plain-configure.log)" >&2; exit 2; }
# No log yet reads as 0 lines. grep -c prints its count and exits 1 on zero,
# so the status is discarded, never answered with a second value.
log_lines() {
  [ -f "$P/build/.ninja_log" ] || { echo 0; return; }
  local c; c=$(command grep -vc '^#' "$P/build/.ninja_log") || true; echo "${c:-0}"
}
obj_lines() {
  [ -f "$P/build/.ninja_log" ] || { echo 0; return; }
  awk -F'\t' '!/^#/ && $4 ~ /\.o$/' "$P/build/.ninja_log" | wc -l
}
declare -A PW PC PO
prc=0
for step in cold noop edit; do
  [ "$step" = edit ] && edit "$P/src"
  l0=$(log_lines); o0=$(obj_lines); t0=$(now)
  ninja -C "$P/build" "$TARGET" >"$W/plain-$step.log" 2>&1 || prc=$?
  t1=$(now)
  PW[$step]=$(secs "$t0" "$t1"); PC[$step]=$(( $(log_lines) - l0 )); PO[$step]=$(( $(obj_lines) - o0 ))
done

# ---- driver, route B ------------------------------------------------------
D=$W/driver; unpack "$D/src"
# probe_count <log>: task builds whose .drv names a `cmTC_` output. A drv
# gone before it is read is no answer (status 2), never a zero.
probe_count() {
  local n=0 d
  for d in $(command grep -oE "^building '[^']*-ninja-build(-[^'/]*)?\.drv'" "$1" | command grep -v "\.drv\.drv'$" | cut -d"'" -f2); do
    [ -f "$d" ] || { echo "NO ANSWER: $d gone before it was read" >&2; return 2; }
    if command grep -q 'cmTC_' "$d"; then n=$((n + 1)); fi
  done
  echo "$n"
}
declare -A DW DT DA DP
drc=0
for step in cold noop edit; do
  [ "$step" = edit ] && edit "$D/src"
  t0=$(now)
  nix build --extra-experimental-features "$FEAT" --impure --no-link --print-build-logs --expr "
    let pkgs = $PKGS; in pkgs.mkRecursivePackage {
      name = \"compare-$SUBJECT\";
      src = builtins.path { path = $D/src; name = \"compare-src\"; };
      target = \"$TARGET\";
      install = \"mkdir -p \$out && touch \$out/built\";
    }" >"$W/driver-$step.log" 2>&1 || drc=$?
  t1=$(now)
  DW[$step]=$(secs "$t0" "$t1")
  # grep -c prints 0 and exits 1 on no match: keep the count, drop the status.
  # A task derivation is ninja-build or ninja-build-<file>; its dynamic twin adds .drv.
  DT[$step]=$(command grep -E "^building '[^']*-ninja-build(-[^'/]*)?\.drv'" "$W/driver-$step.log" | command grep -vc "\.drv\.drv'") || true
  DA[$step]=$(command grep -c "^building '" "$W/driver-$step.log") || true
  DP[$step]=$(probe_count "$W/driver-$step.log") || exit 2
done

python3 - "$OUT" "$REV" "$SUBJECT" "$SRC" "$TARGET" "$EDIT" "$prc" "$drc" \
  "${PW[cold]}" "${PW[noop]}" "${PW[edit]}" "${PC[cold]}" "${PC[noop]}" "${PC[edit]}" \
  "${PO[cold]}" "${PO[noop]}" "${PO[edit]}" \
  "${DW[cold]}" "${DW[noop]}" "${DW[edit]}" "${DT[cold]}" "${DT[noop]}" "${DT[edit]}" \
  "${DA[cold]}" "${DA[noop]}" "${DA[edit]}" "${DP[cold]}" "${DP[noop]}" "${DP[edit]}" <<'PY'
import json, sys
a = sys.argv[1:]
out, rev, subject, src, target, edit, prc, drc = a[:8]
n = list(map(float, a[8:]))
steps = ("cold", "noop", "edit")
rec = {
    "axis": "incremental edit (ROADMAP item 7, axis 1)",
    "driver_rev": rev, "subject": subject, "subject_src": src,
    "target": target, "edited_file": edit,
    "plain": {"route": "real ninja, persistent build dir", "exit_code": int(prc),
              "wall_seconds": dict(zip(steps, n[0:3])),
              "commands_run": dict(zip(steps, map(int, n[3:6]))),
              "objects_compiled": dict(zip(steps, map(int, n[6:9])))},
    "driver": {"route": "B, mkRecursivePackage (configure and install included)",
               "exit_code": int(drc),
               "wall_seconds": dict(zip(steps, n[9:12])),
               "task_derivations_built": dict(zip(steps, map(int, n[12:15]))),
               "derivations_built": dict(zip(steps, map(int, n[15:18]))),
               "probe_task_builds": dict(zip(steps, map(int, n[18:21])))},
}
problems = []
if rec["plain"]["commands_run"]["noop"] != 0:
    problems.append("plain no-op ran commands")
if rec["driver"]["task_derivations_built"]["noop"] != 0:
    problems.append("driver no-op built tasks")
if rec["plain"]["commands_run"]["edit"] == 0:
    problems.append("plain edit ran nothing: the edit did not reach the build")
if rec["driver"]["derivations_built"]["edit"] == 0:
    problems.append("driver edit built nothing: the edit did not reach the build")
if problems:
    rec["control_failures"] = problems
if rec["driver"]["task_derivations_built"]["cold"] < rec["plain"]["objects_compiled"]["cold"]:
    rec["notes"] = ["driver cold step reused tasks an earlier run left in this store; it is not a cold build"]
failed = int(prc) != 0 or int(drc) != 0
path = out + (".failed" if failed else "")
with open(path, "w") as fh:
    json.dump(rec, fh, indent=2, sort_keys=True)
print(json.dumps(rec, indent=2, sort_keys=True))
if problems:
    print("CONTROL FAILED: " + "; ".join(problems), file=sys.stderr)
sys.exit(1 if failed or problems else 0)
PY
