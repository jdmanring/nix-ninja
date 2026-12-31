#!/usr/bin/env bash
# Does every changelog row carry its own version, and is the sequence sound?
#
# A version number is hand-maintained, so nothing stops two rows carrying the
# same one, or a row whose number is out of step with the row above it. Both
# make the older of the pair unreachable by name in the one table a reader looks
# a deliverable up in, and neither changes any row's text. Two rows were
# numbered the same in a single edit before this check existed.
#
# The four checks, each able to fail on its own:
#   unique    every row's version appears once, EXCEPT the upstream milestones
#             whose one release is described by two rows
#   ordered   the version sequence descends from the top of the table to the
#             bottom, which is what makes "newest first" true rather than
#             asserted
#   contiguous  a row numbered under one milestone follows the row above it:
#             the same milestone with the next count down, or a milestone
#             released at zero whose count leads it. Sorted version order is not
#             that, because 0.2.0-dev.188 sorts above 0.3.0
#   manifest  `Cargo.toml`'s version equals the newest row's, so the two cannot
#             drift into answering a reader differently
#   dates     a row's date equals the date of the newest commit it cites, which
#             is the rule the changelog header states and nothing held until
#             2026-11-18: three rows disagreed with their own commits
#
# The manifest is compared, and that is what makes the number mean something.
# The newest row and `Cargo.toml` carry the same version, so a reader who opens
# the manifest learns where the tree is. The bump re-keys (the manifest is in
# the task binary's fileset; measured GLOBAL RE-KEY), which is why it is batched,
# not why it is skipped: an earlier version of this gate documented a split,
# and the cost of that was a manifest that answered a reader wrongly.
#
# A VERSION BELOW 1.0 IS A CLAIM. It names a milestone only when that milestone
# has been met (`docs/RELEASE_POLICY.md`), so a manifest saying `0.3.x` before
# `0.3`'s criteria are met claims something nobody delivered. The roadmap's
# table is where "met" is written, and this gate reads it rather than a list of
# its own: two places saying which milestones are met would drift.
#
# ROWS SHIPPED UNDER THE PREVIOUS RULE KEEP THEIR NUMBERS, so the table is not
# one sequence: the rows under the current rule carry a pre-release and count
# deliveries, and the rows below them count under the previous numbering, from
# `0.3.187` down to `0.3.1`, then `0.2.0`. Each row therefore has to follow the
# row above it in ITS OWN order, not in SemVer's: same milestone with the count
# one lower, or a milestone released at zero. Sorting is not that test.
#
# THE CURRENT RULE'S ROWS ARE DELIVERY RUNS SEPARATED BY MILESTONE ROWS. A run
# counts down by one and names one milestone throughout. A milestone row closes
# the run BELOW it and opens the one ABOVE: `0.3.0` sits above the `0.2.0-dev.N`
# run that led to it and below the `0.3.0-dev.N` run that follows it, which is
# what the release policy means by the commit that meets `0.3` taking `0.3.0`.
# Two earlier versions of this check were wrong here: the first refused that row
# outright ("no row may sit above the run"), the second allowed exactly one above
# a single run, and neither could hold a table with a delivery after a release
# (measured 2026-12-31, the day after `0.3.0` landed). Below the last run, still,
# only rows the previous numbering describes.
#
# No build, no daemon, no machine: seconds, safe during a round.
#
#   PASS       every row's version is unique where it must be, each follows the
#              row above it, and the manifest matches the newest row
#   FAIL       a duplicate, a row out of its own order, or a manifest that
#              disagrees with the newest row
#   NO ANSWER  the changelog is absent, or carries no version rows
#
#   --self-test  five literal tables, two the rule accepts and three it refuses:
#                seconds, no changelog, no manifest, no git. Every shape in it was
#                a real table or a real mistake.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
[ -f "$ROOT/Cargo.toml" ] || { echo "NO ANSWER: no Cargo.toml above $0"; exit 2; }
cd "$ROOT" || exit 2

DOC=CHANGELOG.md
[ -f "$DOC" ] || { echo "NO ANSWER: $DOC is absent"; exit 2; }

# UPSTREAM MILESTONES MAY SHARE A VERSION, and they are named rather than
# inferred: `0.1` and `0.2` are `pdtpartners/nix-ninja`'s, where one release is
# described by two rows. Anything else duplicated is a defect.
dups=$(python3 - "$DOC" <<'PY'
import re, sys
from collections import Counter
# A VERSION MAY CARRY A PRE-RELEASE SUFFIX, which is where a delivery count
# lives while a milestone is open (`0.2.0-dev.188`). The pattern before this one
# demanded three bare numbers, so the first row written under the current rule
# would have been reported UNPARSED rather than read.
VER = re.compile(r'^\| (\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?) \|')
# A ROW THIS CANNOT PARSE IS NOT A ROW IT MAY IGNORE. MEASURED 2026-11-18 by
# audit: inserting `| 0.4.0-rc1 | ... |` above the newest row produced PASS,
# because the strict pattern skipped it and "newest row" stayed 0.3.105. Every
# table data row (a pipe line that is not a separator) is therefore counted,
# and one that names no three-part version is reported rather than passed over.
rows, unparsed = [], []
for l in open(sys.argv[1], errors='replace'):
    if not l.startswith('|'):
        continue
    if re.match(r'^\|[\s:|-]+\|?\s*$', l):   # separator row
        continue
    if re.match(r'^\|\s*version\s*\|\s*date\b', l, re.I):   # column header
        continue
    m = VER.match(l)
    if m:
        rows.append(m.group(1))
    else:
        unparsed.append(l.rstrip()[:70])
for u in unparsed:
    print('UNPARSED ' + u)
c = Counter(rows)
allowed = {'0.1.0', '0.2.0'}
for v in sorted(v for v, n in c.items() if n > 1 and v not in allowed):
    print('DUPLICATE ' + v)
PY
)
if [ -n "$dups" ]; then
  printf '%s\n' "$dups" | while IFS= read -r line; do
    case "$line" in
      UNPARSED*)  printf 'FAIL unparseable row      %s\n' "${line#UNPARSED }" ;;
      DUPLICATE*) printf 'FAIL duplicate version    %s appears on more than one row\n' "${line#DUPLICATE }" ;;
    esac
  done
  echo
  echo "FAIL: $DOC carries a version row this gate cannot read, or a duplicate."
  exit 1
fi

# EACH ROW FOLLOWS THE ROW ABOVE IT IN ITS OWN ORDER.
sequence() {  # sequence <changelog>; its verdicts on stdout, its status the answer
python3 - "$1" <<'PY'
import re, sys

VER = r'(\d+)\.(\d+)\.(\d+)(?:-dev\.(\d+))?'

def parse(path):
    out = []
    for l in open(path, errors='replace'):
        m = re.match(r'^\| ' + VER + r' \|', l)
        if m:
            maj, mi, pa, dev = m.groups()
            out.append((int(maj), int(mi), int(pa), int(dev) if dev is not None else None))
    return out

rows = parse(sys.argv[1])
if not rows:
    print("NO ANSWER: no version rows parsed from the changelog")
    sys.exit(2)

def name(r):
    maj, mi, pa, dev = r
    return f"{maj}.{mi}.{pa}" + (f"-dev.{dev}" if dev is not None else "")

bad = 0
# A ROW EITHER COUNTS A DELIVERY OR OPENS A MILESTONE. Under this rule the count
# is the pre-release (`0.2.0-dev.188`); under the previous one it was the patch
# (`0.3.188`). A row at zero with neither opens a milestone.
def delivery(r):
    maj, mi, pa, dev = r
    if dev is not None:
        return dev
    if pa > 0:
        return pa
    return None

# THE BLOCK SHIPPED UNDER THE PREVIOUS RULE IS READ ON ITS OWN. It is not one
# count either: `0.3.1` is followed by `0.2.0`, so the run restarts at each
# milestone that opens. A row must therefore be one below the row above it in
# its own milestone, or open the milestone below that one.
def opens(r):
    return r[3] is None and r[2] == 0

# A MILESTONE ROW SPLITS THE DELIVERY RUNS; IT DOES NOT END THE TABLE. `0.3.0`
# is itself a delivery, so it sits above the `0.2.0-dev.N` run that led to it and
# below the `0.3.0-dev.N` run that follows it. Read as ONE run, no table can hold
# both. MEASURED 2026-12-31: the first delivery after the `0.3.0` release was
# refused by a rule written before any release existed under it.
# The three shapes that go wrong, one check each:
#   * a run is adjacent, and names one milestone throughout;
#   * its count descends by one per row;
#   * a milestone row EQUALS the milestone of the run above it, if there is one,
#     and is GREATER than that of the run below it, if there is one.
dev = [i for i, r in enumerate(rows) if r[3] is not None]
if dev:
    end = dev[-1] + 1                 # rows[:end] is the current rule's region
    region = rows[:end]
    runs, i = [], 0
    while i < len(region):
        if region[i][3] is None:
            if not opens(region[i]):
                print(f"FAIL not contiguous      {name(region[i])} sits among the delivery rows and opens no milestone")
                bad += 1
            above = runs[-1][1] if runs else None
            below = next((r for r in region[i + 1:] if r[3] is not None), None)
            if above is not None and above[:2] != region[i][:2]:
                print(f"FAIL not contiguous      {name(region[i])} does not close the {name(above)} run above it")
                bad += 1
            if below is not None and below[:2] >= region[i][:2]:
                print(f"FAIL not contiguous      {name(region[i])} does not open a milestone above the {name(below)} run below it")
                bad += 1
            i += 1
            continue
        j = i
        while j < len(region) and region[j][3] is not None:
            j += 1
        runs.append((i, region[i]))
        for k in range(i, j - 1):
            if region[k][:2] != region[k + 1][:2]:
                print(f"FAIL not contiguous      {name(region[k])} is followed by {name(region[k + 1])}, of another milestone")
                bad += 1
            elif delivery(region[k + 1]) != delivery(region[k]) - 1:
                print(f"FAIL not contiguous      {name(region[k])} is followed by {name(region[k + 1])}")
                bad += 1
        i = j
    if not runs:
        print("FAIL not contiguous      no row under this rule counts a delivery")
        bad += 1
    # BELOW THE RUN, THE ROWS THAT SHIPPED BEFORE THE RULE. A row there either
    # opens a milestone or counts a delivery under the old numbering, which the
    # block below continues; a row that does neither has no place in a table.
    if end < len(rows) and not (opens(rows[end]) or rows[end][2] > 0):
        print(f"FAIL not contiguous      {name(rows[end - 1])} is followed by {name(rows[end])}, which neither opens a milestone nor counts a delivery")
        bad += 1
    old = rows[end:]
else:
    old = rows

for above, below in zip(old, old[1:]):
    same = below[:2] == above[:2] and below[3] is None and below[2] == above[2] - 1
    # `0.2.0` and `0.1.0` each have two rows: one upstream release, two entries.
    twin = below == above
    opened = opens(below) and below[:2] < above[:2]
    if not (same or twin or opened):
        print(f"FAIL not descending      {name(above)} is followed by {name(below)}")
        bad += 1

if bad:
    print()
    print(f"FAIL: {bad} version-sequence defect(s) in {sys.argv[1]}.")
    sys.exit(1)
print(f"OK   version sequence    {len(rows)} row(s), each following the one above it")
PY
}

# THE RULE'S OWN CONTROL. Every shape below was a real table or a real mistake:
# the table as the 0.3.0 release left it, that table with the first delivery
# after the release, and three the rule must refuse.
if [ "${1:-}" = --self-test ]; then
  T=$(mktemp -d "${TMPDIR:-/tmp}/cv-self.XXXXXX") || { echo "NO ANSWER: no temp directory"; exit 2; }
  fixture() { local f=$1 r; shift
    { printf '| version | date | delivered | verified by |\n|---|---|---|---|\n'
      for r in "$@"; do printf '| %s | 2026-01-01 | x | y |\n' "$r"; done; } > "$T/$f"; }
  fixture good-now   0.3.0 0.2.0-dev.188 0.3.187
  fixture good-next  0.3.0-dev.2 0.3.0-dev.1 0.3.0 0.2.0-dev.188 0.3.187
  fixture bad-order  0.3.0-dev.1 0.3.0-dev.2 0.3.0 0.3.187
  fixture bad-split  0.3.0-dev.1 0.3.0 0.3.0-dev.2 0.3.187
  fixture bad-mixed  0.3.0-dev.1 0.2.0-dev.5 0.3.187
  selfbad=0
  want() { local rc
    sequence "$T/$2" >/dev/null 2>&1; rc=$?
    if [ "$rc" -ne "$1" ]; then
      printf 'FAIL self-test            %-10s wanted rc %s, got %s\n' "$2" "$1" "$rc"
      selfbad=1
    fi; }
  want 0 good-now
  want 0 good-next
  want 1 bad-order
  want 1 bad-split
  want 1 bad-mixed
  rm -rf "$T"
  [ "$selfbad" = 0 ] || { echo; echo "FAIL: the sequence rule and its control disagree."; exit 1; }
  echo "PASS: the rule accepts a released table and the delivery after it, and refuses three broken ones"
  exit 0
fi

sequence "$DOC"; seqrc=$?
if [ "$seqrc" -ne 0 ]; then
  exit "$seqrc"
fi

# THE MANIFEST AND THE NEWEST ROW ARE ONE NUMBER. Read as text rather than
# parsed, since the field is a single quoted string in both places.
newest=$(python3 - "$DOC" <<'PY'
import re, sys
for l in open(sys.argv[1], errors='replace'):
    m = re.match(r'^\| (\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?) \|', l)
    if m:
        print(m.group(1)); break
PY
)
cargo=$(command grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')
if [ -z "$newest" ] || [ -z "$cargo" ]; then
  echo "NO ANSWER: cannot read both versions (newest row '${newest}', Cargo.toml '${cargo}')"
  exit 2
fi
if [ "$newest" != "$cargo" ]; then
  echo "FAIL manifest version    Cargo.toml says $cargo, the newest row is $newest"
  echo "  (the bump re-keys: batch it, price it, and land both in one change)"
  echo
  echo "FAIL: the manifest and the changelog disagree."
  exit 1
fi
echo "OK   manifest version    $cargo matches the newest row"

# A ROW'S DATE IS ITS NEWEST CITED COMMIT'S DATE, which the changelog header
# defines and nothing checked. Reproduced 2026-11-18 by audit: three rows
# disagreed with their own commits (0.3.89, 0.3.54, 0.3.53), and the renumbering
# rests on this definition, so a wrong date misplaces a deliverable in the only
# ordering a reader has. Skipped when git cannot resolve a hash: that is the
# citation gate's subject, and it refuses loudly there.
datebad=$(python3 - "$DOC" <<'PY'
import re, subprocess, sys
rowre = re.compile(r'^\| (\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?) \| (\d{4}-\d{2}-\d{2}) \|')
hashre = re.compile(r'`([0-9a-f]{7,40})`')
out = []
for n, l in enumerate(open(sys.argv[1], errors='replace'), 1):
    m = rowre.match(l)
    if not m:
        continue
    ver, date = m.group(1), m.group(2)
    ds = []
    for h in hashre.findall(l):
        r = subprocess.run(['git', 'log', '-1', '--format=%ad', '--date=short', h],
                           capture_output=True, text=True)
        if r.returncode == 0 and r.stdout.strip():
            ds.append(r.stdout.strip())
    if ds and max(ds) != date:
        out.append(f"{ver}|{date}|{max(ds)}")
print('\n'.join(out))
PY
)
if [ -n "$datebad" ]; then
  printf '%s\n' "$datebad" | while IFS='|' read -r ver said real; do
    printf 'FAIL row date             %s says %s, its newest commit is %s\n' "$ver" "$said" "$real"
  done
  echo
  echo "FAIL: a row's date is not its newest cited commit's date."
  exit 1
fi
echo "OK   row dates           each equals its newest cited commit's date"

echo
echo "PASS: every changelog row carries its own version, in sequence."
exit 0
