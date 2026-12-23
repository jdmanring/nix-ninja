#!/usr/bin/env bash
# Axis 3 of the comparison (docs/ROADMAP.md item 7): objects compiled in one
# store, taken from a binary cache by another that never compiled them.
#
# TWO STORES ON ONE MACHINE, AND THE RECORD SAYS SO. Store A builds the
# package. Its task outputs, and only those, are copied to a file:// binary
# cache. Store B starts with none of them. What this establishes is the
# mechanism: a task's key and its output pass through an ordinary cache.
# Two machines add a network, two kernels and two CPUs, and stay item 9's.
#
# FOUR READINGS:
#   cold       store A, new and with no cache: every task is built.
#   edit       store B, the cache, one source file edited: the edited compile
#              and what depends on it are built and the rest are fetched. A
#              task built here that has the derivation of one the cache held is a
#              miss and fails the run. The package derivation differs from A's, so it runs;
#              nothing can be answered by fetching the finished package.
#   no-cache   store B, the same source with a changed compiler flag: no task
#              may be fetched, because every object differs. A cache
#              that answered here would be answering the wrong key.
#   identity   a task with the same derivation in both stores has the output
#              store A built.
# The baseline is a build without the cache, which is the cold reading.
#
# Usage: bench/compare-substitution.sh [out.json]   settings: bench/scratch-stores.sh
# Exit: 0 with a record, 1 when a build failed or a check did not hold
# (record diverted to .failed), 2 when nothing could be measured.
set -uo pipefail
# shellcheck source=bench/scratch-stores.sh
. "$(dirname "$0")/scratch-stores.sh"
scratch_setup
OUT=${1:-bench-substitution-$SUBJECT-$(date +%Y%m%dT%H%M%S).json}
A=$W/a B=$W/b CACHE=file://$W/cache
unpack "$W/src"
cp -R "$W/src" "$W/src-edit"
edit_source "$W/src-edit"

declare -A T RC
build() {  # build <step> <store> <expression>
  local t0 t1
  t0=$(now)
  in_store "$2" build --impure --no-link --print-build-logs --expr "$3" > "$W/$1.log" 2>&1; RC[$1]=$?
  t1=$(now); T[$1]=$(secs "$t0" "$t1")
  built_tasks "$W/$1.log" > "$W/$1.built"
  split_probes "$2" "$W/$1.built" "$W/$1.tasks" "$W/$1.probes"
  [ "${RC[$1]}" -eq 0 ] || echo "$1 failed: $(command grep -m1 -E 'error:|FAILED|ABORTED' "$W/$1.log")" >&2
}

build cold "$A" "$(driver_expr "$W/src")"
[ "${RC[cold]}" -eq 0 ] || { tail -20 "$W/cold.log" >&2; no_answer "the subject does not build in a scratch store"; }
finished "$A" "$W/cold.tasks" > "$W/a.outputs" || exit 2
[ -s "$W/a.outputs" ] || no_answer "store A holds no task output"
cut -d' ' -f1 "$W/a.outputs" | sed 's/$/^*/' > "$W/a.installables"
mapfile -t installables < "$W/a.installables"
in_store "$A" copy "${installables[@]}" --to "$CACHE" > "$W/copy.log" 2>&1 || no_answer "the copy to the cache failed: $(tail -1 "$W/copy.log")"

SUBSTITUTERS="$CACHE daemon https://cache.nixos.org"
build edit "$B" "$(driver_expr "$W/src-edit")"
# fetched <step>: how many of A's tasks had an output copied from the cache.
# Counted by output path, because a task below the edit has a derivation of
# another name in B while its resolved form, and so its output, is A's.
fetched() {
  command grep -oE "copying path '[^']+' from 'file://" "$W/$1.log" | cut -d"'" -f2 | sort -u > "$W/$1.copied"
  awk 'NR == FNR { c[$1] = 1; next }
       { for (i = 2; i <= NF; i++) if ($i in c) { n++; break } }
       END { print n + 0 }' "$W/$1.copied" "$W/a.outputs"
}
# A task that ran because its input changed and wrote what A's wrote is no miss:
# the symlink libz.so is one, and the record names it among the outputs built.
cut -d' ' -f1 "$W/a.outputs" | sort | comm -12 - "$W/edit.tasks" > "$W/missed"
labels "$B" "$W/edit.tasks" > "$W/edit.names" || exit 2
# Tasks whose derivation is the same in both stores must have the same output.
cut -d' ' -f1 "$W/a.outputs" | sort | comm -23 - "$W/edit.tasks" > "$W/candidates"
: > "$W/held"
while IFS= read -r d; do [ -f "$B$d" ] && echo "$d" >> "$W/held"; done < "$W/candidates"
finished "$B" "$W/held" > "$W/same.out" || exit 2
sort "$W/same.out" > "$W/same"
sort "$W/a.outputs" | comm -23 "$W/same" - > "$W/mismatch"

# The flag has to change the object. An unused macro alone leaves it the same
# byte for byte, and an archive of the same objects is rightly fetched.
build flag "$B" "$(driver_expr "$W/src" "-DNN_SCRATCH_FLAG=1 -frecord-gcc-switches")"

n() { wc -l < "$1"; }
python3 -I - "$OUT" "$REV" "$SUBJECT" "$SRC" "$TARGET" "$EDIT" "$(machine)" \
  "${RC[edit]}" "${RC[flag]}" "${T[cold]}" "${T[edit]}" "${T[flag]}" \
  "$(n "$W/cold.tasks")" "$(n "$W/edit.tasks")" "$(n "$W/flag.tasks")" "$(fetched edit)" "$(fetched flag)" "$(n "$W/same")" "$(n "$W/mismatch")" \
  "$(n "$W/cold.probes")" "$(n "$W/edit.probes")" "$(n "$W/flag.probes")" "$(n "$W/missed")" "$W/edit.names" <<'PY'
import json, sys
a = sys.argv[1:]
out, rev, subject, src, target, edit, machine, erc, frc = a[:9]
tc, te, tf = map(float, a[9:12])
cold, edited, flag, fetched, flagged, same, mismatch, pc, pe, pf, missed = map(int, a[12:23])
built = open(a[23]).read().split()
rec = {
    "axis": "substitution between stores (ROADMAP item 7, axis 3)",
    "scope": "two stores on one machine through a file:// binary cache",
    "driver_rev": rev, "subject": subject, "subject_src": src, "target": target,
    "edited_file": edit,
    "machine": json.loads(machine),
    "store_state": "two new stores; only task outputs of store A are in the cache",
    "cold": {"tasks_built": cold, "probe_tasks": pc, "wall_seconds": tc},
    "edit": {"exit_code": int(erc), "tasks_built": edited, "outputs_built": built, "tasks_fetched": fetched,
             "built_though_cached": missed,
             "same_derivation_checked": same, "same_derivation_other_output": mismatch, "probe_tasks": pe, "wall_seconds": te},
    "changed_flag": {"exit_code": int(frc), "tasks_built": flag, "tasks_fetched": flagged, "probe_tasks": pf, "wall_seconds": tf},
    "wall_clock_note": "each store fetches the toolchain in its first build, so cold and edit include it",
}
problems = []
if fetched == 0: problems.append("nothing came from the cache")
if not any(o.endswith(".o") for o in built): problems.append("the edit compiled nothing, so it did not reach the build")
if missed: problems.append(f"{missed} task(s) were built although the cache held the result")
if edited + fetched != cold: problems.append("built and fetched tasks do not add up to the package")
if same == 0: problems.append("no derivation is in both stores, so no output was compared")
if mismatch: problems.append(f"{mismatch} task(s) have another output than store A built")
if flag != cold or flagged: problems.append("control: a changed flag did not rebuild every task")
if problems: rec["problems"] = problems
bad = bool(problems) or erc != "0" or frc != "0"
with open(out + (".failed" if bad else ""), "w") as fh:
    json.dump(rec, fh, indent=2, sort_keys=True); fh.write("\n")
print(json.dumps(rec, indent=2, sort_keys=True))
for p in problems: print("FAIL: " + p, file=sys.stderr)
sys.exit(1 if bad else 0)
PY
