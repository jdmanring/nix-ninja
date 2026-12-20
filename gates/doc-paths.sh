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
# Usage: doc-paths.sh
#   PASS  every published path a tracked document names exists
#   FAIL  a named path is absent, listed as document and path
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
echo "PASS: every published path the documents name exists ($n citations)"
