#!/usr/bin/env bash
# Does every file, link and anchor a published document names still exist?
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
# Two more questions of the same kind. Does another document link every page of
# `docs/`? A page nothing links is not found: the packaging guide was one from
# the day it was written. Do the design notes name every `NIX_NINJA_*` variable
# the crates spell as a string outside their tests? A setting is otherwise known
# only to a reader of the source.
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

pages=0 bad=0
while IFS= read -r page; do
  pages=$((pages+1))
  if ! git grep -qE "(\]\(|\]: )([^) ]*/)?${page##*/}([#) ]|$)" -- '*.md' ":(exclude,literal)$page"; then
    echo "  no document links $page"
    bad=$((bad+1))
  fi
done < <(git ls-files 'docs/*.md')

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
        if not frag:
            continue
        checks += 1
        if path not in cache:
            cache[path] = anchors(path) if os.path.isfile(path) else set()
        if frag not in cache[path]:
            print('  ' + d + ': ' + t + '  (no heading in ' + path + ' gives that anchor)')
            bad += 1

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
  echo "FAIL: a document links a file or an anchor that is not there"
  exit 1
fi
[ "$lrc" -eq 0 ] || { printf '%s\n' "$linkout"; echo "NO ANSWER: the link check could not run"; exit 2; }

echo "PASS: every published path the documents name exists ($n citations), $pages pages linked, $vars variables named, $linkout"
