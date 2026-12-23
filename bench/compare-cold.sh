#!/usr/bin/env bash
# Axis 4 of the comparison (docs/ROADMAP.md item 7): total wall clock from
# scratch, the driver against real ninja.
#
# BOTH SIDES ARE THE SAME PACKAGE IN A NIX DERIVATION on the same store, with
# the same cores, and both clocks cover unpack, configure, build and install.
# Every round has a nonce of its own in every source file, so no round can
# reuse another's objects, and the order of the two sides alternates. The
# record keeps every reading; the median is a summary, not a replacement.
#
# THE CONTROL is the count of objects. The warm-up runs in a new store and must
# compile what ninja compiles. A later round may fall short of it only by files
# the build generates, which carry no nonce and are rightly taken from the
# round before; the record names them, and a source file among them fails it.
#
# WHAT IT DOES NOT MEASURE. Neither ccache nor distcc is a side yet, and one
# machine is one machine.
#
# Usage: bench/compare-cold.sh [out.json]   settings: bench/scratch-stores.sh
#   NN_ROUNDS  builds of each side (default 5)
# Exit: 0 with a record, 1 when a build failed or a check did not hold
# (record diverted to .failed), 2 when nothing could be measured.
set -uo pipefail
# shellcheck source=bench/scratch-stores.sh
. "$(dirname "$0")/scratch-stores.sh"
scratch_setup
OUT=${1:-bench-cold-$SUBJECT-$(date +%Y%m%dT%H%M%S).json}
ROUNDS=${NN_ROUNDS:-5}
ROOT=$W/store
: > "$W/readings"
for ((r = 0; r <= ROUNDS; r++)); do
  NONCE=$(date +%s%N)
  unpack "$W/src-$r"
  sides="driver plain"
  [ $((r % 2)) -eq 0 ] || sides="plain driver"
  for side in $sides; do
    log=$W/$side-$r.log
    t0=$(now)
    in_store "$ROOT" build --impure --no-link --print-build-logs --expr "$("${side}_expr" "$W/src-$r")" > "$log" 2>&1; rc=$?
    t1=$(now)
    if [ "$side" = driver ]; then
      built_tasks "$log" > "$W/b"; split_probes "$ROOT" "$W/b" "$W/b.tasks" "$W/b.probes"
      labels "$ROOT" "$W/b.tasks" > "$W/names-$r" || exit 2
      objs=$(objects "$W/names-$r") tasks=$(wc -l < "$W/b.tasks") probes=$(wc -l < "$W/b.probes")
      comm -23 "$W/names-0" "$W/names-$r" | command grep '\.o$' >> "$W/reused" || true
    else
      objs=$(command grep -oE 'Building (C|CXX) object [^ ]+' "$log" | sort -u | wc -l) tasks=0 probes=0
    fi
    # Round 0 is the warm-up: it fetches the toolchain, so its time is no reading.
    echo "$side $r $rc $(secs "$t0" "$t1") $objs $tasks $probes" >> "$W/readings"
    [ "$rc" -eq 0 ] || echo "$side round $r failed: $(command grep -m1 'error' "$log")" >&2
  done
done
# An output is named by its path with - for /, and an object by its target and
# then its source: x-CMakeFiles-t.dir-sub-a.c.o is x/sub/a.c of target t.
sort -u -o "$W/reused" "$W/reused"
find "$W/src-0" -type f -printf '/%P\n' | tr / - > "$W/sources"
: > "$W/stale"
while IFS= read -r o; do
  s=${o##*.dir-}; s=${s##*__-}; s=${s%.o}
  command grep -q -- "-${s//./\\.}\$" "$W/sources" && echo "$o" >> "$W/stale"
done < "$W/reused"
python3 -I - "$OUT" "$REV" "$SUBJECT" "$SRC" "$TARGET" "$(machine)" "$W/readings" "$W/reused" "$W/stale" <<'PY'
import json, statistics, sys
out, rev, subject, src, target, machine, path, reused, stale = sys.argv[1:]
reused, stale = (open(p).read().split() for p in (reused, stale))
sides, warm = {"driver": [], "plain": []}, {}
for line in open(path):
    side, r, rc, sec, *counts = line.split()
    row = (int(rc), float(sec), *map(int, counts))
    if r == "0": warm[side] = row
    else: sides[side].append(row)
def summary(rows):
    s = [x[1] for x in rows]
    return {"seconds": s, "median_seconds": round(statistics.median(s), 3), "spread_seconds": round(max(s) - min(s), 3),
            "objects_compiled": sorted({x[2] for x in rows}), "exit_codes": sorted({x[0] for x in rows})}
rec = {
    "axis": "total wall clock from scratch (ROADMAP item 7, axis 4)",
    "driver_rev": rev, "subject": subject, "subject_src": src, "target": target,
    "machine": json.loads(machine),
    "store_state": "a store holding the toolchain; every source file new in every round",
    "scope": "both sides unpack, configure, build and install inside a Nix derivation",
    "driver": {**summary(sides["driver"]), "tasks_built": sorted({x[3] for x in sides["driver"]}),
               "probe_tasks": sorted({x[4] for x in sides["driver"]}),
               "objects_compiled_in_warm_up": warm["driver"][2], "generated_objects_reused": reused},
    "plain": summary(sides["plain"]),
}
rec["driver_over_plain"] = round(rec["driver"]["median_seconds"] / rec["plain"]["median_seconds"], 2)
problems = []
if any(x[0] for v in (*sides.values(), warm.values()) for x in v): problems.append("a build failed")
if warm["plain"][2] == 0: problems.append("the plain side compiled nothing")
if {warm["driver"][2], *rec["plain"]["objects_compiled"]} != {warm["plain"][2]}:
    problems.append("in a new store the driver did not compile as many objects as ninja")
if stale: problems.append("a round reused an object of a source that had changed: " + " ".join(stale))
if min(rec["driver"]["objects_compiled"]) + len(reused) < warm["driver"][2]: problems.append("a round compiled fewer objects than the reused ones explain")
if max(rec["driver"]["objects_compiled"]) > warm["driver"][2]: problems.append("a round compiled more objects than the warm-up")
if any(x[3] <= x[2] for x in sides["driver"]): problems.append("a round linked nothing")
if problems: rec["problems"] = problems
with open(out + (".failed" if problems else ""), "w") as fh:
    json.dump(rec, fh, indent=2, sort_keys=True); fh.write("\n")
print(json.dumps(rec, indent=2, sort_keys=True))
for p in problems: print("FAIL: " + p, file=sys.stderr)
sys.exit(1 if problems else 0)
PY
