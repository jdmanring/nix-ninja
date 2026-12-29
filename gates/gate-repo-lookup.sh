#!/usr/bin/env bash
# Does every published gate find this repository?
#
# This is the defect publishing itself introduced. Most gates under `gates/`
# used to locate the repository as `dirname $0` plus two levels, which was
# correct two directories down, where they lay, and wrong here: from `gates/`
# that path is the PARENT of the repository. Every such gate died in a clean
# clone with a nix error naming no flake, so the corpus was readable and not
# runnable, and the same files worked in the tree that wrote them.
#
# Why a static check rather than running them. Running the corpus is minutes to
# hours and needs a daemon. The defect is a property of the file text, and the
# spellings are few, so this asks the question in seconds on a bare clone. The
# companion evidence is a sweep that ran all 81 in a clone, which is where the
# two the first version of this missed were found.
#
# The pattern is `.` `.` reached through any named directory, not only through
# `dirname $0`. Measured: two gates hoisted the directory into
# `$HERE=$(cd "$(dirname "$0")" && pwd)` and then wrote `$HERE/../..`, which a
# `dirname`-only pattern does not see.
#
# A second way to find the wrong tree: `builtins.getFlake (toString $DIR)`.
# A path, unlike a git+file reference, copies the whole directory, untracked
# and ignored files included, and the shared crane source globs every `.rs`
# and `Cargo.toml` in it. Measured: on a checkout holding an untracked probe
# crate, that form built a task binary and a driver that no revision produces,
# while `git+file://` on the same tree built the revision's pair. A gate that
# tests binaries built that way passes a fix living in a file nobody added,
# and the consumer, which fetches by revision, never receives it.
# The CLI form `nix build "$DIR#attr"` is not flagged: the CLI resolves a
# path inside a git repository as git+file, and every gate's directory is
# this repository. Only `getFlake` on a path takes the path form, `toString`
# or a string: `getFlake \"$REPO\"` copied the checkout, 858 MB of it with its
# ignored files, on every run after a change, and 128 places did.
#
# A third: RESOLVING `$0` through its link. The private corpus reaches the
# gates it runs through symlinks (not this one, which runs in CI); any
# `readlink` or `realpath` of `$0`, or a `pwd -P`, follows the link
# into whichever checkout it points at, and the gate then builds that tree's
# HEAD instead of the tree it was invoked from. Measured: five gates did, and
# `cmake-cfg-cache-reads` printed `helper from` another checkout's head while
# the corpus scored it against the tree under test. `cd "$(dirname "$0")"`
# keeps the invoked path.
#
#   PASS       every gate resolves the repository by walking to Cargo.toml
#              from the path it was invoked by, and none evaluates it as a
#              path flake
#   FAIL       a gate climbs a fixed depth, resolves its own link, or
#              evaluates the tree as a path
#   NO ANSWER  there is no gates/ directory to read, or it holds no scripts
set -uo pipefail
ROOT=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
[ -f "$ROOT/Cargo.toml" ] || { echo "NO ANSWER: no Cargo.toml above $0"; exit 2; }
cd "$ROOT" || exit 2

[ -d gates ] || { echo "NO ANSWER: no gates/ directory under $ROOT"; exit 2; }

PATTERN='(\$[A-Za-z_][A-Za-z0-9_]*|dirname[^)]*)\)?/\.\./\.\.|cd +\.\./\.\.'
seen=0; bad=0
for f in gates/*.sh; do
  [ -f "$f" ] || continue
  seen=$((seen + 1))
  # COMMENT LINES ARE NOT CODE, and this gate's own header spells the pattern
  # out to explain it, so a whole-file match reports itself. The same reasoning
  # applies to every gate: a header describing the defect is documentation.
  # A ninja `command =` line is fixture DATA a gate writes out, never shell
  # it runs: nss's signing edge is literally `command = cd ../../; true`.
  hits=$(command grep -vE '^[[:space:]]*(#|command = )' "$f" | command grep -nE "$PATTERN")
  if [ -n "$hits" ]; then
    echo "FAIL fixed-depth lookup   $(basename "$f")"
    printf '%s\n' "$hits" | sed 's/^/    /' | head -2
    bad=$((bad + 1))
  fi
  hits=$(command grep -vE '^[[:space:]]*#' "$f" \
    | command grep -nE '(readlink|realpath)\b[^|;&#]*\$\{?(0|BASH_SOURCE)|pwd[[:space:]]+-P')
  if [ -n "$hits" ]; then
    echo "FAIL link-resolved \$0    $(basename "$f")"
    printf '%s\n' "$hits" | sed 's/^/    /' | head -2
    bad=$((bad + 1))
  fi
  hits=$(command grep -vE '^[[:space:]]*#' "$f" \
    | command grep -nE 'getFlake[[:space:]]*(\([[:space:]]*toString|"[^"]*[/$])')
  # A variable that holds a whole reference is not a path: its getFlake
  # argument is `$FLAKE`, never the directory.
  for v in $(sed -nE 's/^[[:space:]]*([A-Z]+)=.*git\+file.*/\1/p' "$f" | sort -u); do
    hits=$(printf '%s\n' "$hits" | command grep -vF "getFlake \"\$$v")
  done
  if [ -n "$hits" ]; then
    echo "FAIL path-flake eval      $(basename "$f")"
    printf '%s\n' "$hits" | sed 's/^/    /' | head -2
    bad=$((bad + 1))
  fi
done

[ "$seen" -gt 0 ] || { echo "NO ANSWER: read 0 scripts under gates/"; exit 2; }
if [ "$bad" -gt 0 ]; then
  echo
  echo "FAIL: $bad finding(s) over $seen published gate(s). A fixed-depth climb"
  echo "  cannot run in a clone: walk up to the directory holding Cargo.toml. A"
  echo "  link-resolved \$0 measures the tree the corpus link points into: walk"
  echo "  up from dirname \"\$0\". A path-flake eval builds untracked files: use"
  echo "  getFlake \"git+file://\$DIR?shallow=1\"."
  exit 1
fi
echo
echo "PASS: every published gate locates the repository from any depth and evaluates it as its git tree ($seen read)."
exit 0
