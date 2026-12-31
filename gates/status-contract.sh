#!/usr/bin/env bash
# Does the public status page still describe this tree?
#
# docs/STATUS.md is the one page a stranger reads first, and every sentence on
# it is a claim about this repository that rots in silence: a link moves, a
# version advances in Cargo.toml while the page keeps the old number, a gate the
# page names gets renamed. None of those change the page's text, so nothing
# fails and the page goes on reading as current. That is the same shape as a
# stale commit count, one level up: a document asserting a state nobody derives.
#
# The page is also the last public artifact with no gate at all (measured
# 2026-11-17: `grep -l STATUS.md gates/*.sh` returned nothing).
# Every other public document already had one: the roadmap has
# roadmap-numbers.sh and the changelog has changelog-citations.sh. The status
# page had a reader's trust.
#
# What it checks, derived from the page's own falsifiable claims:
#   links       every relative link resolves to a file in this tree
#   version     the bolded version equals Cargo.toml's, pre-release and all
#   other copy  no other X.Y.Z on the page, and no "so N says" delivery count,
#               disagrees with it (the page once said 0.2.0-dev.170 and, two
#               sentences on, 166). The count is the `-dev.N` identifier when
#               the version carries one, else the point release, as the older
#               rows and the previous release rule counted it.
#   tag         a referenced vX.Y.Z tag exists in this clone
#   gates       every gates/<name>.sh the page names exists
#   corpus size the count the page states for `gates/` equals the directory's
#
# What this does not check, stated because an earlier version claimed it: the
# page's sentence that a milestone is in progress is not compared against the
# roadmap, and the gate never reads `docs/ROADMAP.md`. The roadmap's own
# milestone claim is `roadmap-numbers.sh`'s subject, and duplicating it here
# would be a second live record of the same fact.
#
# No build, no daemon, no machine: seconds, safe during a round. It reads the
# DOCUMENT, so a red result means fix the page, not do-not-spend-the-machine.
#
#   PASS       every link resolves and every derived value matches
#   FAIL       a claim on the page disagrees with the tree
#   NO ANSWER  the page or Cargo.toml is absent, or a version or the stated
#              corpus count cannot be read (a check that read nothing refuses
#              rather than passing over an empty population)
#
#   gates/status-contract.sh --self-test   break a copy of the page in the ways
#              it has been wrong and require a FAIL naming each one
set -uo pipefail
# SELF-LOCATING, not depth-dependent, and it must follow the symlink: this gate
# is invoked from the tracked `gates/` directory and symlinked into the private
# corpus, which sits one level deeper. Walking up to the directory that holds
# Cargo.toml works from either, which is the pattern the other published gates
# already use.
ROOT=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
[ -f "$ROOT/Cargo.toml" ] || { echo "NO ANSWER: no Cargo.toml above $0"; exit 2; }
cd "$ROOT" || exit 2

PAGE=docs/STATUS.md
if [ "${1:-}" = --self-test ]; then
  T=$(mktemp -d) || exit 2
  trap 'rm -rf "$T"' EXIT
  bad=0
  # On a page that fails already, an arm could be refused for the old reason.
  "$0" >/dev/null 2>&1 || { echo "NO ANSWER: the page itself does not pass; fix that first"; exit 2; }
  arm() {  # arm <what must be named> <sed program>
    sed -E "$2" docs/STATUS.md > "$T/page.md"
    if cmp -s docs/STATUS.md "$T/page.md"; then echo "NO ANSWER: the '$1' arm changed nothing"; bad=2; return; fi
    out=$(NN_STATUS_PAGE="$T/page.md" "$0" 2>&1); rc=$?
    if [ "$rc" -eq 1 ] && command grep -q "^FAIL $1" <<<"$out"; then echo "OK   refused: $1"
    else echo "FAIL a page with a wrong '$1' was not refused (rc $rc)"; bad=1; fi
  }
  arm "version" 's/\*\*(0\.[0-9]+)\.[0-9]+/\*\*\1.1/'
  arm "other version" 's/^## Current direction$/&\n\nThe tree is at 0.2.0-dev.9./'
  # TWO COUNTS, BECAUSE ONE CAN AGREE. The check compares each "so N says" against
  # the delivery count, and this arm used the literal 1 until 2026-12-30, when the
  # tree reached delivery 1 and the arm went inert: it was then REFUSING nothing
  # and reporting OK, because the gate agreed with a number the arm had chosen to
  # be right. Two distinct counts cannot both be the delivery count, whatever it
  # is, so the arm discriminates on every tree instead of on some.
  arm "point count" 's/^## Current direction$/&\n\nA count, so 1 says how much is done, and so 2 says how much is not./'
  arm "corpus size" 's/(`gates\/` carries )[0-9]+/\11/'
  [ "$bad" -eq 0 ] && echo "PASS: every broken page is refused"
  exit "$bad"
fi
PAGE=${NN_STATUS_PAGE:-$PAGE}
[ -f "$PAGE" ] || { echo "NO ANSWER: $PAGE is absent"; exit 2; }
[ -f Cargo.toml ] || { echo "NO ANSWER: Cargo.toml is absent, so the version cannot be derived"; exit 2; }

fail=0; checked=0
bad() { printf 'FAIL %-22s %s\n' "$1" "$2"; fail=$((fail + 1)); }
ok()  { printf 'OK   %-22s %s\n' "$1" "$2"; checked=$((checked + 1)); }

# A MENTION IS NOT A LINK, and a relative one resolves against docs/, not the
# root. An external URL is not this gate's subject: it can rot for reasons no
# commit here fixes, so it is counted and reported rather than failed.
links=$(command grep -oE '\]\([^)]+\)' "$PAGE" | sed -E 's/^\]\(//; s/\)$//')
rel=0; ext=0; badlinks=0
while IFS= read -r l; do
  [ -n "$l" ] || continue
  case "$l" in
    http://*|https://*) ext=$((ext + 1)); continue ;;
  esac
  rel=$((rel + 1))
  l=${l%%#*}  # a heading in the page; the file is what this check reads
  # TRACKED, NOT MERELY PRESENT. `-e` asks the working tree, so a link to a
  # file that exists only because it is untracked passes here and 404s for a
  # reader who clones. `git ls-files` is the question a stranger's clone
  # answers. Measured 2026-11-18 by audit.
  if ! git ls-files --error-unmatch "docs/$l" >/dev/null 2>&1 && [ ! -e "docs/$l" ]; then
    bad "link resolves" "$l (from $PAGE)"
    badlinks=$((badlinks + 1))
  elif [ -e "docs/$l" ] && ! git ls-files --error-unmatch "docs/$l" >/dev/null 2>&1; then
    bad "link tracked" "$l exists here but is untracked, so a clone 404s"
    badlinks=$((badlinks + 1))
  fi
done <<LINKS
$links
LINKS
[ "$rel" -gt 0 ] || bad "link population" "parsed no relative link from $PAGE, so the check read nothing"
[ "$badlinks" -eq 0 ] && [ "$rel" -gt 0 ] && ok "links" "$rel relative link(s) resolve, $ext external not judged"

# THE VERSION IS STATED TWICE ON THE PAGE, bolded in prose and again in the
# Authority section, so both spellings are read: the count is the discriminator
# for a page that grows a third, as the changelog table's row count was.
cargo=$(command grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')
[ -n "$cargo" ] || { echo "NO ANSWER: Cargo.toml names no version"; exit 2; }
# THE COUNT IS THE DISCRIMINATOR, NOT THE TEXT. Two bolded versions with one of
# them right would compare unequal as a joined string only by accident of
# ordering, so the distinct values are counted first: exactly one is required,
# and it must be the manifest's. An earlier version compared `sort -u` output as
# a string, which is a list test pretending to be a set test.
claimed_list=$(command grep -oE '\*\*[0-9]+\.[0-9]+\.[0-9]+(-dev\.[0-9]+)?\*\*' "$PAGE" | tr -d '*' | sort -u)
claimed_n=$(printf '%s\n' "$claimed_list" | command grep -c . || true)
if [ "$claimed_n" -eq 0 ]; then
  bad "version" "the page states no bolded development version, so this check read nothing"
elif [ "$claimed_n" -gt 1 ]; then
  bad "version" "the page states $claimed_n different bolded versions ($(printf '%s' "$claimed_list" | tr '\n' ' ')); one is required"
elif [ "$claimed_list" != "$cargo" ]; then
  bad "version" "the page says $claimed_list, Cargo.toml says $cargo"
else
  ok "version" "$claimed_list matches Cargo.toml"
fi

# A SECOND COPY OF THE NUMBER. The page carried the version in bold and the
# point release again in the next sentence, and only the first was read.
# A PAST VERSION NAMES A VERSION THAT WAS RELEASED, and the page legitimately
# says one is met or is the next to take. What was wrong was two numbers for
# WHERE THE TREE IS, so only the current form (a pre-release identifier) and
# the manifest's own release are compared.
others=$(command grep -oE '[0-9]+\.[0-9]+\.[0-9]+-dev\.[0-9]+' "$PAGE" | sort -u | command grep -vxF "$cargo" | tr '\n' ' ' || true)
if [ -n "$others" ]; then bad "other version" "the page also says $others, Cargo.toml says $cargo"; fi
# THE DELIVERY COUNT IS THE PRE-RELEASE IDENTIFIER WHEN THERE IS ONE, and the
# point release when the manifest names a release with no pre-release: those are
# the two shapes a number has under the policy, and each counts in its own field.
delivery=$([[ "$cargo" =~ -dev\.([0-9]+)$ ]] && echo "${BASH_REMATCH[1]}" || echo "${cargo##*.}")
count=$(tr '\n' ' ' < "$PAGE" | command grep -oE 'so [0-9]+ says' | command grep -oE '[0-9]+' | sort -u | command grep -vxF "$delivery" | tr '\n' ' ' || true)
if [ -n "$count" ]; then bad "point count" "the page counts $count, the delivery count is $delivery"; fi
[ -z "$others$count" ] && ok "one version" "no other copy disagrees"

# A TAG THE PAGE NAMES MUST EXIST. The page's tag sentence is the one claim a
# reader acts on directly, by checking it out.
#
# A MISSING TAG IS NOT A STALE PAGE UNTIL THIS CLONE PROVES IT FETCHED TAGS.
# `git clone --depth 1` fetches no tags at all, so the first version of this
# check reported the page stale in the very clone CI uses. The clone's
# SHALLOWNESS is the wrong question: a full clone made with `--no-tags` is not
# shallow and is just as tag-less. What decides it is whether the repository has
# any tag at all, so a tree with none is refused rather than judged.
tag=$(command grep -oE '\bv[0-9]+\.[0-9]+\.[0-9]+\b' "$PAGE" | head -1)
if [ -n "$tag" ]; then
  anytag=$(git tag -l | head -1)
  if [ -z "$anytag" ]; then
    echo "NO ANSWER: $PAGE names $tag, but this working copy carries no tags at all."
    echo "  A depth-1 or --no-tags clone is the usual cause, and so is a fresh"
    echo "  'git clone', which fetches none by default. This is not a stale page:"
    echo "  the check cannot see a tag, so it refuses rather than blame the text."
    echo "  Fetch them and re-run:  git fetch --tags"
    exit 2
  fi
  if git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null 2>&1; then
    ok "tag exists" "$tag"
  else
    bad "tag exists" "$tag is named on the page and is not a tag in this clone, which carries $(git tag -l | wc -l) tag(s)"
  fi
fi

# EVERY GATE THE PAGE NAMES IS IN THE PUBLIC TREE. The page's verification
# surface is a promise about what a clone can run, so a named script that has
# moved is a broken promise the page keeps making.
named=$(command grep -oE 'gates/[A-Za-z0-9._-]+\.sh' "$PAGE" | sort -u)
if [ -z "$named" ]; then
  bad "gate population" "the page names no gates/<script>, so the check read nothing"
else
  g=0; badnamed=0
  while IFS= read -r s; do
    [ -n "$s" ] || continue
    g=$((g + 1))
    [ -f "$s" ] || { bad "gate exists" "$s is named on the page and is not in this tree"; badnamed=$((badnamed + 1)); }
  done <<GATES
$named
GATES
  # NOT gated on $fail: that counts every earlier check, so a broken link would
  # silently suppress this line and the "gates named" reading would go missing
  # rather than report. Each check carries its own count.
  [ "$badnamed" -eq 0 ] && ok "gates named" "$g script(s) exist"
fi

# A COUNT THE PAGE STATES ABOUT ITS OWN CORPUS. `gates/` holds many scripts and
# the page says how many; that number rots the moment one is added, and nothing
# derived it. The page's phrasing is the population: the count it states IS the
# number of `gates/*.sh` in the tree.
stated=$(command grep -oE '`gates/` carries [0-9]+ scripts' "$PAGE" | command grep -oE '[0-9]+' | head -1)
if [ -z "$stated" ]; then
  # A REWORDING MUST NOT SILENCE THE CHECK. An earlier version wrapped this in
  # `if [ -n "$stated" ]` with no else, so changing "carries" to "holds" made
  # the check vanish and the gate pass one check short. Measured 2026-11-18 by
  # audit; the link and gate-population checks already refuse on "read nothing".
  bad "corpus size" "the page states no \`gates/\` script count, so this check read nothing"
else
  actual=$(command ls gates/*.sh 2>/dev/null | wc -l | tr -d ' ')
  if [ "$stated" = "$actual" ]; then
    ok "corpus size" "$stated script(s) under gates/, as stated"
  else
    bad "corpus size" "the page says $stated scripts under gates/, the tree has $actual"
  fi
fi

echo
if [ "$fail" -eq 0 ]; then
  echo "PASS: every claim on $PAGE agrees with the tree ($checked checked)."
  exit 0
fi
echo "FAIL: $fail claim(s) on $PAGE no longer describe this tree."
exit 1
