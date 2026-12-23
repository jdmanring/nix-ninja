#!/usr/bin/env bash
# Axis 2 of the comparison (docs/ROADMAP.md item 7): a package build killed
# partway and started again. How much finished work is done twice?
#
# BOTH SIDES ARE THE SAME PACKAGE IN A NIX DERIVATION, killed with signal 9.
# The driver's kill comes when NN_KILL_AFTER compiles have started and ninja's
# when that many have finished, because that is when each prints one; ninja is
# therefore further along when it dies, and the record gives what had finished
# on either side. The plain side runs real ninja; its
# build directory lives in the sandbox and goes with it, so it starts from
# zero. That is the baseline the roadmap names. It is not a claim about ninja
# in a persistent directory, which also keeps its finished objects.
#
# WHAT IS COUNTED. Before the restart the store is asked which of the tasks
# that started have their outputs. The restart must build none of those.
# Tasks in flight at the kill are redone, and are counted apart: they are the
# work a kill costs. A task is known by the output it is named after, so one
# that came back under another derivation still counts as done twice. On the
# plain side the same count is the objects ninja reports compiling again.
# The driver's tasks include links and ninja's compiles do not.
#
# THE CONTROL is the plain side: it is counted by the same rule and must
# show finished work redone. A run where it does not was not killed partway,
# and neither was one where ninja had compiled everything.
#
# Usage: bench/compare-resume.sh [out.json]   settings: bench/scratch-stores.sh
#   NN_KILL_AFTER  compiles seen in the log before the kill (default 12)
# Exit: 0 with a record, 1 when a build failed or a check did not hold
# (record diverted to .failed), 2 when nothing could be measured.
set -uo pipefail
# shellcheck source=bench/scratch-stores.sh
. "$(dirname "$0")/scratch-stores.sh"
scratch_setup
OUT=${1:-bench-resume-$SUBJECT-$(date +%Y%m%dT%H%M%S).json}
KILL_AFTER=${NN_KILL_AFTER:-12}
ROOT=$W/store
unpack "$W/src"
DRIVER=$(driver_expr "$W/src")
PLAIN=$(plain_expr "$W/src")

prime "$ROOT" "$DRIVER" "$PLAIN"

build() {  # build <expression> <log>
  in_store "$ROOT" build --impure --no-link --print-build-logs --expr "$1" > "$2" 2>&1
}
# compiles_started <side> <log>
compiles_started() {
  local n
  if [ "$1" = driver ]; then
    built_tasks "$2" > "$W/seen"; split_probes "$ROOT" "$W/seen" "$W/seen.t" "$W/seen.p"; n=$(wc -l < "$W/seen.t")
  else
    n=$(command grep -cE 'Building (C|CXX) object' "$2") || true
  fi
  echo "${n:-0}"
}
# kill_partway <side> <expression> <log>: status 0 when it was killed running
kill_partway() {
  local pid n i
  # Its own session, so the group is this build and nothing else.
  export -f in_store; export NIX FEAT JOBS W
  setsid bash -c 'root=$1 expr=$2; in_store "$root" build --impure --no-link --print-build-logs --expr "$expr"' \
    _ "$ROOT" "$2" > "$3" 2>&1 &
  pid=$!
  for ((i = 0; i < 12000; i++)); do
    kill -0 "$pid" 2>/dev/null || return 1
    n=$(compiles_started "$1" "$3") || { kill -KILL -- "-$pid" 2>/dev/null; exit 2; }
    if [ "$n" -ge "$KILL_AFTER" ]; then
      kill -KILL -- "-$pid" 2>/dev/null
      wait "$pid" 2>/dev/null
      return 0
    fi
    sleep 0.1
  done
  kill -KILL -- "-$pid" 2>/dev/null
  return 1
}

t0=$(now); kill_partway driver "$DRIVER" "$W/driver-1.log" || no_answer "the driver build ended before it could be killed; lower NN_KILL_AFTER (log: $(tail -1 "$W/driver-1.log"))"
t1=$(now); DK=$(secs "$t0" "$t1")
built_tasks "$W/driver-1.log" > "$W/d1"; split_probes "$ROOT" "$W/d1" "$W/d1.tasks" "$W/d1.probes"
finished "$ROOT" "$W/d1.tasks" > "$W/d1.out" || exit 2
cut -d' ' -f1 "$W/d1.out" > "$W/d1.done"
labels "$ROOT" "$W/d1.tasks" > "$W/d1.names" || exit 2
labels "$ROOT" "$W/d1.done" > "$W/d1.finished" || exit 2
t0=$(now); build "$DRIVER" "$W/driver-2.log"; drc=$?; t1=$(now); DR=$(secs "$t0" "$t1")
built_tasks "$W/driver-2.log" > "$W/d2"; split_probes "$ROOT" "$W/d2" "$W/d2.tasks" "$W/d2.probes"
labels "$ROOT" "$W/d2.tasks" > "$W/d2.names" || exit 2
comm -12 "$W/d1.finished" "$W/d2.names" > "$W/redone"
comm -13 "$W/d1.finished" "$W/d1.names" > "$W/inflight"
sort -u "$W/d1.names" "$W/d2.names" > "$W/all"

t0=$(now); kill_partway plain "$PLAIN" "$W/plain-1.log" || no_answer "the plain build ended before it could be killed; lower NN_KILL_AFTER"
t1=$(now); PK=$(secs "$t0" "$t1")
t0=$(now); build "$PLAIN" "$W/plain-2.log"; prc=$?; t1=$(now); PR=$(secs "$t0" "$t1")
# With its output in a log, ninja prints an edge when it finishes, so these are
# finished compiles.
compiled() { command grep -oE 'Building (C|CXX) object [^ ]+' "$1" | sort -u; }
compiled "$W/plain-1.log" > "$W/p1"; compiled "$W/plain-2.log" > "$W/p2"
comm -12 "$W/p1" "$W/p2" > "$W/predone"

n() { wc -l < "$1"; }
python3 -I - "$OUT" "$REV" "$SUBJECT" "$SRC" "$TARGET" "$KILL_AFTER" "$(machine)" \
  "$drc" "$prc" "$DK" "$DR" "$PK" "$PR" \
  "$(n "$W/all")" "$(n "$W/d1.tasks")" "$(n "$W/d1.finished")" "$(n "$W/inflight")" "$(n "$W/d2.tasks")" "$(n "$W/redone")" "$(n "$W/d2.probes")" \
  "$(n "$W/p2")" "$(n "$W/p1")" "$(n "$W/predone")" <<'PY'
import json, sys
a = sys.argv[1:]
out, rev, subject, src, target, after, machine, drc, prc = a[:9]
dk, dr, pk, pr = map(float, a[9:13])
total, started, done, inflight, second, redone, probes, ptotal, pstarted, predone = map(int, a[13:])
rec = {
    "axis": "resume after a kill (ROADMAP item 7, axis 2)",
    "driver_rev": rev, "subject": subject, "subject_src": src, "target": target,
    "machine": json.loads(machine),
    "store_state": "a new store holding the toolchain and nothing of the subject",
    "killed_after_compiles_seen": int(after),
    "driver": {"route": "B, mkRecursivePackage", "exit_code": int(drc),
               "tasks": total, "started_before_kill": started, "finished_before_kill": done,
               "in_flight_at_kill": inflight, "built_after_restart": second,
               "finished_tasks_rebuilt": redone, "probe_tasks_after_restart": probes,
               "seconds_until_kill": dk, "seconds_after_restart": dr},
    "plain": {"route": "real ninja in a Nix derivation", "exit_code": int(prc),
              "compiles": ptotal, "finished_before_kill": pstarted,
              "compiled_again_after_restart": predone,
              "seconds_until_kill": pk, "seconds_after_restart": pr},
}
problems = []
if done == 0: problems.append("nothing had finished before the kill, so there was nothing to resume")
if second == 0: problems.append("the restart built nothing: the first build was not killed partway")
if redone: problems.append(f"{redone} finished task(s) were built again")
if done + second != total: problems.append("finished and rebuilt tasks do not add up to the task count")
if predone == 0: problems.append("control: the plain restart repeated nothing")
if pstarted >= ptotal: problems.append("control: ninja had compiled everything before the kill")
if problems: rec["problems"] = problems
bad = bool(problems) or drc != "0" or prc != "0"
with open(out + (".failed" if bad else ""), "w") as fh:
    json.dump(rec, fh, indent=2, sort_keys=True); fh.write("\n")
print(json.dumps(rec, indent=2, sort_keys=True))
for p in problems: print("FAIL: " + p, file=sys.stderr)
sys.exit(1 if bad else 0)
PY
