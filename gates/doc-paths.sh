#!/usr/bin/env bash
# DOES EVERY FILE A PUBLISHED DOCUMENT NAMES STILL EXIST?
#
# The roadmap, the changelog and the design notes point a reader at files by
# path: `crates/nix-ninja/src/local_edge.rs`, `gates/run-all.sh`. A rename or
# a move leaves the text naming a file the clone does not have, and nothing
# reads it. Commit hashes in the same documents are `changelog-citations.sh`'s;
# this asks the same question of paths.
#
# THE SUBJECT IS A BACKTICKED PATH UNDER A DIRECTORY THIS REPOSITORY PUBLISHES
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
  others=$(git ls-files '*.md' | command grep -vxF "$page")
  # shellcheck disable=SC2086 # one word a document, none with a space
  if ! command grep -qE "(\]\(|\]: )([^) ]*/)?${page##*/}([#)]|$)" $others; then
    echo "  no document links $page"
    bad=$((bad+1))
  fi
done < <(git ls-files 'docs/*.md')

names=$(git ls-files 'crates/*/src/*.rs' | command grep -vE '/tests/|_tests\.rs$' \
  | xargs grep -hoE '"NIX_NINJA_[A-Z_]+"' | tr -d '"' | sort -u)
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
echo "PASS: every published path the documents name exists ($n citations), $pages pages linked, $vars variables named"
