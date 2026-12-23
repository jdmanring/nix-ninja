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
# inside recursive-nix, the consumer's configuration) in a store that starts
# with the toolchain and nothing of the subject. An edit changes the
# package's source, so the package derivation runs again, configure included,
# and the driver inside it re-derives every task; tasks whose derivation did
# not change are already valid and are not built. Work done is counted from
# the nix log's `building '...'` lines, and the record names the output of
# every task the edit built.
# Configure's try_compile probes are task builds too on this route, and CMake
# names each probe directory at random, so every configure (every edit)
# builds them afresh: on zlib 17 of the edit's 20 task builds were `cmTC_*`
# probes. A ninja shim that hands `cmTC_*` targets to real ninja never makes
# them derivations, so the record counts them apart (`probe_tasks`).
#
# THE TWO WALL CLOCKS DO NOT COVER THE SAME STEPS, and the record says so:
# the driver's includes evaluation and the package's unpack, configure and
# install, which a plain incremental build never repeats. That is the cost of
# the route as the consumer runs it, not a defect of the harness.
#
# Usage: bench/compare-incremental.sh [out.json]   settings: bench/scratch-stores.sh
# Exit: 0 with a record, 1 when a build failed or a check did not hold
# (record diverted to .failed), 2 when nothing could be measured.
set -uo pipefail
# shellcheck source=bench/scratch-stores.sh
. "$(dirname "$0")/scratch-stores.sh"
scratch_setup
OUT=${1:-bench-incremental-$SUBJECT-$(date +%Y%m%dT%H%M%S).json}
ROOT=$W/store
STEPS="cold noop edit"
declare -A PW PC PO DW
prc=0 drc=0

# ---- plain ninja ----------------------------------------------------------
P=$W/plain
unpack "$P/src"
for e in pkgs.stdenv.cc pkgs.cmake pkgs.ninja ${NN_INPUTS:-}; do
  t=$(host "let pkgs = $PKGS; in $e") && [ -n "$t" ] || no_answer "$e did not build"
  PATH=$t/bin:$PATH
done
cmake -S "$P/src" -B "$P/build" -G Ninja -DCMAKE_BUILD_TYPE=Release >"$W/plain-configure.log" 2>&1 \
  || no_answer "plain configure failed: $(tail -1 "$W/plain-configure.log")"
# ran <pattern>: the commands .ninja_log holds whose output matches it.
ran() { [ -f "$P/build/.ninja_log" ] || { echo 0; return; }; awk -F'\t' -v p="$1" '!/^#/ && $4 ~ p { n++ } END { print n + 0 }' "$P/build/.ninja_log"; }
for step in $STEPS; do
  [ "$step" != edit ] || edit_source "$P/src"
  l0=$(ran .) o0=$(ran '[.]o$') t0=$(now)
  ninja -C "$P/build" -j "$JOBS" "$TARGET" >"$W/plain-$step.log" 2>&1 || prc=$?
  t1=$(now)
  PW[$step]=$(secs "$t0" "$t1"); PC[$step]=$(($(ran .) - l0)); PO[$step]=$(($(ran '[.]o$') - o0))
done

# ---- driver, route B ------------------------------------------------------
unpack "$W/driver/src"
prime "$ROOT" "$(driver_expr "$W/driver/src")"
for step in $STEPS; do
  [ "$step" != edit ] || edit_source "$W/driver/src"
  t0=$(now)
  in_store "$ROOT" build --impure --no-link --print-build-logs --expr "$(driver_expr "$W/driver/src")" >"$W/$step.log" 2>&1 || drc=$?
  t1=$(now)
  DW[$step]=$(secs "$t0" "$t1")
  built_tasks "$W/$step.log" > "$W/$step.built"
  split_probes "$ROOT" "$W/$step.built" "$W/$step.tasks" "$W/$step.probes"
  labels "$ROOT" "$W/$step.tasks" > "$W/$step.names" || exit 2
done

# The object each side compiled again has to be the edited file's.
mapfile -t again < <(command grep -oE 'Building (C|CXX) object [^ ]+' "$W/plain-edit.log" | cut -d' ' -f4; command grep '\.o$' "$W/edit.names")
right=yes; names_edit "${again[@]}" || right=no

python3 -I - "$OUT" "$REV" "$SUBJECT" "$SRC" "$TARGET" "$EDIT" "$(machine)" "$W" "$prc" "$drc" "$right" \
  "${PW[cold]}" "${PW[noop]}" "${PW[edit]}" "${PC[cold]}" "${PC[noop]}" "${PC[edit]}" \
  "${PO[cold]}" "${PO[noop]}" "${PO[edit]}" "${DW[cold]}" "${DW[noop]}" "${DW[edit]}" <<'PY'
import json, sys
a = sys.argv[1:]
out, rev, subject, src, target, edit, machine, w, prc, drc, right = a[:11]
n = a[11:]
steps = ("cold", "noop", "edit")
def by_step(values, kind): return dict(zip(steps, map(kind, values)))
def lines(step, what): return open(f"{w}/{step}.{what}").read().split()
names = {s: lines(s, "names") for s in steps}
plain = {"route": "real ninja, persistent build dir", "exit_code": int(prc),
         "wall_seconds": by_step(n[0:3], float), "commands_run": by_step(n[3:6], int),
         "objects_compiled": by_step(n[6:9], int)}
driver = {"route": "B, mkRecursivePackage (evaluation, unpack, configure and install included)",
          "exit_code": int(drc), "wall_seconds": by_step(n[9:12], float),
          "tasks_built": {s: len(names[s]) for s in steps},
          "objects_compiled": {s: sum(o.endswith(".o") for o in names[s]) for s in steps},
          "probe_tasks": {s: len(lines(s, "probes")) for s in steps},
          "outputs_built_by_edit": names["edit"]}
rec = {
    "axis": "incremental edit (ROADMAP item 7, axis 1)",
    "driver_rev": rev, "subject": subject, "subject_src": src, "target": target, "edited_file": edit,
    "machine": json.loads(machine),
    "store_state": "a new store holding the toolchain and nothing of the subject; cold, noop and edit follow each other in it",
    "plain": plain, "driver": driver,
}
problems = []
# Objects, not commands: a project that globs its sources (yaml-cpp) has ninja
# run CMake's glob check on every call.
if plain["objects_compiled"]["noop"]: problems.append("control: the plain no-op compiled objects")
if driver["tasks_built"]["noop"] or driver["probe_tasks"]["noop"]: problems.append("control: the driver's no-op built tasks")
if not plain["objects_compiled"]["cold"]: problems.append("control: the plain build compiled nothing")
if driver["objects_compiled"]["cold"] != plain["objects_compiled"]["cold"]:
    problems.append("the two sides did not compile the same number of objects from scratch")
if right != "yes": problems.append("the edit compiled an object that is not the edited file's")
if not plain["objects_compiled"]["edit"]: problems.append("the edit reached no object of the plain build")
if driver["objects_compiled"]["edit"] != plain["objects_compiled"]["edit"]:
    problems.append("the edit did not compile the same number of objects on both sides")
if plain["commands_run"]["edit"] - plain["commands_run"]["noop"] <= plain["objects_compiled"]["edit"]:
    problems.append("the plain edit linked nothing")
if driver["tasks_built"]["edit"] <= driver["objects_compiled"]["edit"]: problems.append("the driver's edit linked nothing")
if problems: rec["problems"] = problems
bad = bool(problems) or prc != "0" or drc != "0"
with open(out + (".failed" if bad else ""), "w") as fh:
    json.dump(rec, fh, indent=2, sort_keys=True); fh.write("\n")
print(json.dumps(rec, indent=2, sort_keys=True))
for p in problems: print("FAIL: " + p, file=sys.stderr)
sys.exit(1 if bad else 0)
PY
