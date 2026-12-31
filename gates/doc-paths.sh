#!/usr/bin/env bash
# Do the documents name files that exist, parse, and stay reachable?
#
# The roadmap, the changelog and the design notes point a reader at files by
# path: `crates/nix-ninja/src/local_edge.rs`, `gates/run-all.sh`. A rename or
# a move leaves the text naming a file the clone does not have, and nothing
# reads it. Commit hashes in the same documents are `changelog-citations.sh`'s;
# this asks the same question of paths.
#
# The subject is a backticked PATH under a directory this repository publishes
# (`crates/`, `gates/`, `docs/`, `modules/`, `bench/`, `contrib/`,
# `vendor-n2/`, `.github/`), as the documents spell them. Paths under `local/`
# (the private corpus, a separate repository) and `scripts/` (the consumer's
# tree) are absent from a clone by design and are not judged. A `#anchor` is
# dropped before the test; a pattern holding `*` or `<` is not a path.
#
# Five more questions of the same kind. Does another document link every page
# this repository publishes? A page nothing links is not found: the packaging
# guide was one from the day it was written. Do the design notes name every
# `NIX_NINJA_*` variable
# the crates spell as a string outside their tests? A setting is otherwise known
# only to a reader of the source. And does a page parse the way it reads: a heading
# level that skips, a table row whose cells do not match its own header, a fence
# left open? A reader sees an orphaned section or a shifted column, and a parser
# reading the same page as data sees a different document. And does a name that is
# only in the private `local/gates/` say so? A published gate is written bare, so
# a bare `run-all.sh` reads as one of the 120 in `gates/` and is not among them.
# And does a documented Nix feature list match the one CI installs, spelled
# the way that ADDS to a machine's own settings rather than replacing them?
#
# Usage: doc-paths.sh
#   PASS  every published path a tracked document names exists, every page is
#         linked and every variable named
#   FAIL  the ones that are not, listed
#   NO ANSWER  the repository or its documents cannot be read
set -u
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
[ -f "$REPO/Cargo.toml" ] || { echo "NO ANSWER: no Cargo.toml above $0"; exit 2; }
cd "$REPO" || exit 2
DOCS=$( { git ls-files '*.md'; git ls-files --others --exclude-standard '*.md'; } 2>/dev/null ) \
  || { echo "NO ANSWER: cannot list the documents"; exit 2; }
[ -n "$DOCS" ] || { echo "NO ANSWER: no markdown documents"; exit 2; }
ROOTS='crates|gates|docs|modules|bench|contrib|vendor-n2|\.github'
n=0 missing=0
while IFS= read -r doc; do
  [ -f "$doc" ] || continue
  while IFS= read -r p; do
    case "$p" in *'*'*|*'<'*) continue ;; esac
    n=$((n+1))
    q=${p%%#*}
    if [ ! -e "$q" ]; then
      echo "  $doc: $p"
      missing=$((missing+1))
    fi
  done < <(command grep -oP '`\K('"$ROOTS"')/[^`\s:]+(?=`)' "$doc")
done <<< "$DOCS"
if [ "$missing" -gt 0 ]; then
  echo "FAIL: $missing of $n named path(s) do not exist"
  exit 1
fi
[ "$n" -gt 0 ] || { echo "NO ANSWER: no document names a published path; the pattern read nothing"; exit 2; }

pages=$(git ls-files '*.md' | command grep -cvE '^(local|vendor-n2|\.github)/' || true)
bad=0

names=$(git grep -hoE '"NIX_NINJA_[A-Z_]+"' -- 'crates/*/src/*.rs' ':!*/tests/*' ':!*_tests.rs' \
  | tr -d '"' | sort -u)
vars=$(printf '%s\n' "$names" | command grep -c .)
[ "$pages" -gt 0 ] && [ "$vars" -gt 0 ] \
  || { echo "NO ANSWER: read $pages page(s) and $vars variable(s)"; exit 2; }
for v in $names; do
  if ! command grep -qw "$v" docs/design.md; then
    echo "  docs/design.md does not name $v"
    bad=$((bad+1))
  fi
done
if [ "$bad" -gt 0 ]; then
  echo "FAIL: $bad page(s) or variable(s) no reader would find"
  exit 1
fi

# A LINK TARGET AND AN ANCHOR ARE READ BY A PERSON, so a dead one is the same
# defect as a dead path: the text reads as checked. MEASURED 2026-12-31:
# `[why this is not cosmetic](#why-v-matters)` in docs/cli.md pointed at a
# heading spelled `### Why -v matters`, and every check above passed it,
# because a `#anchor` is dropped before the path test and no check reads a
# link target at all.
#
# The slug rule is the renderer's documented one: downcase, remove what is
# neither a word character, a space nor a hyphen, then spaces to hyphens. The
# one place it can be wrong is a heading carrying a bare hyphen, where a
# renderer may keep it or drop it; a heading spelled in plain words has one
# slug under either rule, which is how these pages' headings are written.
# Reference definitions (`[x]: path`) are read beside inline links.
linkout=$(python3 - <<'PY'
import os, re, subprocess, sys

BT = chr(96)
NL = chr(10)
ROOT = os.path.realpath('.')


def outside(path):
    """A document that links outside the clone: no reader has that file, and
    opening it would read the machine instead of the repository."""
    rp = os.path.realpath(path)
    return not (rp == ROOT or rp.startswith(ROOT + os.sep))



def run(*a):
    return subprocess.run(a, capture_output=True, text=True).stdout


docs = [p for p in (run('git', 'ls-files', '*.md')
                    + run('git', 'ls-files', '--others', '--exclude-standard', '*.md')).split(NL)
        if p.strip() and not p.startswith('local/') and os.path.isfile(p)]


def unfence(text):
    """The lines outside fenced blocks. A link shown in one is displayed, not followed."""
    keep, infence = [], False
    for line in text.split(NL):
        s = line.lstrip()
        if s.startswith(BT * 3) or s.startswith('~~~'):
            infence = not infence
            continue
        if not infence:
            keep.append(line)
    return NL.join(keep)


INLINE = re.compile(BT + '[^' + BT + NL + ']*' + BT)
LINK = re.compile(r'\[[^\]]*\]\(([^)\s]+)(?:\s+"[^"]*")?\)')
REF = re.compile(r'^\s*\[[^\]]+\]:\s*(\S+)', re.M)


def slug(text):
    return re.sub(r'[^\w\s-]', '', text.strip().lower()).replace(' ', '-')


def anchors(path):
    out, seen = set(), {}
    for line in unfence(open(path, encoding='utf-8', errors='replace').read()).split(NL):
        m = re.match(r'^(#{1,6})\s+(.*?)\s*$', line)
        if not m:
            continue
        h = re.sub(r'\[([^\]]*)\]\([^)]*\)', r'\1', m.group(2)).replace(BT, '')
        k = slug(h)
        n = seen.get(k, 0)
        seen[k] = n + 1
        out.add(k if n == 0 else k + '-' + str(n))
    return out


cache, targets, checks, bad = {}, 0, 0, 0
inbound = {}
for d in docs:
    body = INLINE.sub('', unfence(open(d, encoding='utf-8', errors='replace').read()))
    found = [m.group(1) for m in LINK.finditer(body)] + [m.group(1) for m in REF.finditer(body)]
    for t in found:
        if re.match(r'^(https?:|mailto:|/)', t):
            continue
        if t.startswith('#'):
            path, frag = d, t[1:]
        else:
            p, _, frag = t.partition('#')
            path = os.path.normpath(os.path.join(os.path.dirname(d), p or d))
        if outside(path):
            print('  ' + d + ': ' + t + '  (points outside the repository)')
            bad += 1
            continue
        if not os.path.exists(path):
            print('  ' + d + ': ' + t + '  (no such file)')
            bad += 1
            continue
        targets += 1
        rp = os.path.realpath(path)
        if rp != os.path.realpath(d):
            inbound.setdefault(rp, set()).add(d)
        if not frag:
            continue
        checks += 1
        if path not in cache:
            cache[path] = anchors(path) if os.path.isfile(path) else set()
        if frag not in cache[path]:
            print('  ' + d + ': ' + t + '  (no heading in ' + path + ' gives that anchor)')
            bad += 1

# A BARE `name.sh` READS AS A PUBLISHED GATE, because that is how the 120 in
# `gates/` are written, `gates/README.md` included. A script that exists only
# in the private `local/gates/` is then a path to nowhere. MEASURED
# 2026-12-31: the corpus runner, `run-all.sh`, was named 17 times bare in the
# changelog and the roadmap record, and a reader looked for it in `gates/`.
BARE = re.compile(BT + '([A-Za-z0-9_-]+' + re.escape('.sh') + ')' + BT)
public_gates = set(os.listdir('gates')) if os.path.isdir('gates') else set()
private_gates = set(os.listdir('local/gates')) if os.path.isdir('local/gates') else set()
named = 0
for d in docs:
    for line in unfence(open(d, encoding='utf-8', errors='replace').read()).split(NL):
        for m in BARE.finditer(line):
            n = m.group(1)
            if n in public_gates:
                named += 1
            elif n in private_gates:
                print('  ' + d + ': ' + BT + n + BT + '  (only in local/gates; name its directory)')
                bad += 1
if named == 0:
    print('no bare gate name was read; the pattern found nothing')
    sys.exit(2)


# EVERY PUBLISHED PAGE HAS TO BE REACHABLE FROM ANOTHER ONE. The population is
# what a reader can open: not `local/` (private), not `vendor-n2/` (another
# project text), and not `.github/`, whose template GitHub shows by path under
# the page it belongs to.
POP = [p for p in (run('git', 'ls-files', '*.md')
                    + run('git', 'ls-files', '--others', '--exclude-standard', '*.md')).split(NL)
       if p.strip() and not p.startswith(('local/', 'vendor-n2/', '.github/'))
       and os.path.isfile(p) and not os.path.islink(p) and not outside(p)]
for p in POP:
    if os.path.realpath(p) not in inbound:
        print('  no document links ' + p)
        bad += 1

# A DOCUMENTED FEATURE LIST IS COPIED BY HAND AND HAS AN AUTHORITY TO BE WRONG
# AGAINST: the config CI installs. MEASURED 2026-12-31: README and the packaging
# guide said `experimental-features`, which REPLACES the list, while AGENTS.md
# said the `extra-` form, which adds to it, so a reader following the README
# dropped a feature the machine already had without a message. The authority is
# READ from the action rather than written here, so a change to what CI installs
# moves this check with it instead of leaving a second copy to rot.
AUTH = '.github/actions/setup-nix/action.yml'
want = None
if os.path.isfile(AUTH):
    for line in open(AUTH, encoding='utf-8', errors='replace').read().split(NL):
        m = re.match(r'\s*extra-experimental-features\s*=\s*(.*)$', line)
        if m:
            want = set(m.group(1).split())
if not want:
    print('  ' + AUTH + ' names no extra-experimental-features to compare against')
    sys.exit(2)
FEAT = re.compile(r'^\s*(extra-)?experimental-features\s*=\s*(.*)$')
lists = 0
for d in docs:
    for i, line in enumerate(open(d, encoding='utf-8', errors='replace').read().split(NL), 1):
        m = FEAT.match(line)
        if not m:
            continue
        lists += 1
        got = set(m.group(2).split())
        if not m.group(1):
            print('  ' + d + ':' + str(i) + ': experimental-features replaces the list; the extra- form adds to it')
            bad += 1
        elif got != want:
            miss = 'missing ' + ' '.join(sorted(want - got)) if want - got else 'names ' + ' '.join(sorted(got - want))
            print('  ' + d + ':' + str(i) + ': ' + miss + ', against ' + AUTH)
            bad += 1
if lists == 0:
    print('no documented feature list was read; the pattern found nothing')
    sys.exit(2)

if bad:
    sys.exit(1)
if checks == 0:
    print('no anchor was read; the pattern found nothing')
    sys.exit(2)
print(str(targets) + ' link target(s), ' + str(checks) + ' anchor(s) checked')
PY
)
lrc=$?
if [ "$lrc" -eq 1 ]; then
  printf '%s\n' "$linkout"
  echo "FAIL: a document points a reader at something that is not there"
  exit 1
fi
[ "$lrc" -eq 0 ] || { printf '%s\n' "$linkout"; echo "NO ANSWER: the link check could not run"; exit 2; }

# A PAGE IS ALSO READ AS DATA: by a parser, by a table reader, by the anchor
# list above. MEASURED 2026-12-31: one changelog row carried a pipe inside a
# code span and rendered a column wider than its four-cell header, eight rows
# carried three cells under a four-cell header, docs/design.md had one row whose
# cell count did not match its header, and the roadmap record jumped from H1 to
# H3 at its first section. All ten gates passed every one of them.
#
# vendor-n2 is another project's text under its own license; its pages are not
# reformatted here and not judged. A page whose title its host supplies, a pull
# request template, may open below H1; every other page states its own.
shapeout=$(python3 - <<'PY'
import os, re, subprocess, sys

BT = chr(96)
NL = chr(10)
FENCE = BT * 3


def run(*a):
    return subprocess.run(a, capture_output=True, text=True).stdout


ROOT = os.path.realpath('.')


def outside(path):
    # A tracked name can be a symlink to anywhere on the machine: no reader of
    # this repository has that file, and opening it would read the machine.
    # It is also the entry a fifo arrives in, and a fifo blocks.
    rp = os.path.realpath(path)
    return not (rp == ROOT or rp.startswith(ROOT + os.sep))


docs = [p for p in (run('git', 'ls-files', '*.md')
                    + run('git', 'ls-files', '--others', '--exclude-standard', '*.md')).split(NL)
        if p.strip() and not p.startswith(('local/', 'vendor-n2/'))
        and os.path.isfile(p) and not os.path.islink(p) and not outside(p)]


def pipes(line):
    """The cell pipes a renderer splits on. An escaped pipe is text, and a pipe
    inside a code span still splits the cell, which is why it needs the escape."""
    n, k = 0, 0
    while k < len(line):
        if line[k] == chr(92) and k + 1 < len(line):
            k += 2
            continue
        if line[k] == '|':
            n += 1
        k += 1
    return n


pages, rows, bad = 0, 0, 0
for d in docs:
    pages += 1
    heads, hdr, fences, infence, first = [], None, 0, False, None
    for i, line in enumerate(open(d, encoding='utf-8', errors='replace').read().split(NL), 1):
        s = line.lstrip()
        if s.startswith(FENCE) or s.startswith('~~~'):
            fences += 1
            infence = not infence
            hdr = None
            continue
        if infence:
            continue
        m = re.match(r'^(#{1,6})\s+(.*?)\s*$', line)
        if m:
            if first is None:
                first = (i, len(m.group(1)))
            heads.append((i, len(m.group(1)), m.group(2)[:60]))
            hdr = None
            continue
        if not line.strip().startswith('|'):
            hdr = None
            continue
        n = pipes(line)
        if hdr is None:
            hdr = n
            continue
        if set(line.strip()) <= set('|-: '):
            continue
        rows += 1
        if n != hdr:
            print('  ' + d + ':' + str(i) + ': ' + str(n) + ' pipe(s) under a header of ' + str(hdr))
            bad += 1
    if fences % 2:
        print('  ' + d + ': ' + str(fences) + ' fence line(s), so a block is left open')
        bad += 1
    if not heads:
        print('  ' + d + ': no heading outside a fence')
        bad += 1
        continue
    if first[1] != 1 and not d.startswith('.github/'):
        print('  ' + d + ':' + str(first[0]) + ': the first heading is H' + str(first[1]))
        bad += 1
    for a in range(1, len(heads)):
        if heads[a][1] - heads[a - 1][1] > 1:
            print('  ' + d + ':' + str(heads[a][0]) + ': H' + str(heads[a - 1][1]) + ' to H'
                  + str(heads[a][1]) + ' at ' + heads[a][2])
            bad += 1

if bad:
    sys.exit(1)
if pages == 0 or rows == 0:
    print('read ' + str(pages) + ' page(s) and ' + str(rows) + ' table row(s)')
    sys.exit(2)
print(str(pages) + ' page(s) and ' + str(rows) + ' table row(s) parsed')
PY
)
src=$?
if [ "$src" -eq 1 ]; then
  printf '%s\n' "$shapeout"
  echo "FAIL: a published document's markup does not parse as it reads"
  exit 1
fi
[ "$src" -eq 0 ] || { printf '%s\n' "$shapeout"; echo "NO ANSWER: the markup check could not run"; exit 2; }

echo "PASS: every published path the documents name exists ($n citations), $pages pages linked, $vars variables named, $linkout, $shapeout"
