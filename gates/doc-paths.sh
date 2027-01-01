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
# Seven more questions of the same kind. Does another document link every page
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
# And does a fence holding a command say so, where the page's other
# command blocks are tagged `sh`? And does a page that says `step 4`
# carry a step 4, now that a step is inserted between two others when a
# page is edited and the failure table under it still names the old numbers?
# And does a page name a delivery the way the changelog does? The table states
# one name per row; a page keeping an older spelling sends a reader to a name no
# row carries, and nothing read those names.
# And does a page that gives the gates to run before a pull request give the
# ones the workflow runs? A page can drop one from a list of ten and read as
# complete, which is how `manifest-lock.sh` went missing from CONTRIBUTING
# on 2026-12-31, and that is the gate that refuses the manifest and lock
# disagreeing, which killed two CI legs after v0.3.0 was tagged.
#
# Usage: doc-paths.sh
#   PASS  every published path a tracked document names exists, every page is
#         linked and every variable named
#   FAIL  the ones that are not, listed
#   NO ANSWER  the repository or its documents cannot be read
#
#   gates/doc-paths.sh --self-test   break a copy of the tree once per arm,
#              require a FAIL for each of the seventeen, and a PASS for each of
#              the three shapes the check must leave alone
set -u
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
[ -f "$REPO/Cargo.toml" ] || { echo "NO ANSWER: no Cargo.toml above $0"; exit 2; }
cd "$REPO" || exit 2
#
# A COPY OF THE TREE, BROKEN ONCE PER ARM. Seventeen arms feed four FAIL lines,
# so an arm that narrowed still reads as a gate that works: MEASURED
# 2026-12-31, every arm refused its own mutation, and nothing in the tree
# re-checked that afterwards. The copy is a git worktree, so `git ls-files`
# answers in it as it does here; each arm is reverted before the next.
#
# EACH ARM ALSO NAMES THE LINE ITS OWN CHECK PRINTS, and that third argument is
# the point of the arm: seventeen mutations reach four verdict lines, so an arm
# refused by a DIFFERENT check still shows a red gate while its own check sits
# inert. MEASURED 2026-12-31 by an independent audit of the first version, which
# tested the exit status alone and therefore closed nothing.
if [ "${1:-}" = --self-test ]; then
  BT=$(printf '\140')
  GATE=$REPO/gates/doc-paths.sh
  [ -f "$GATE" ] || { echo "NO ANSWER: $GATE is absent"; exit 2; }
  T=$(mktemp -d) || exit 2
  W=$T/tree
  trap 'git -C "$REPO" worktree remove --force "$W" >/dev/null 2>&1 || rm -rf "$W"; git -C "$REPO" worktree prune >/dev/null 2>&1; rm -rf "$T"' EXIT
  git -C "$REPO" worktree add --detach -q "$W" HEAD >/dev/null 2>&1 \
    || { echo "NO ANSWER: cannot make a scratch worktree in $T"; exit 2; }
  # THE COPY RUNS THIS FILE, NOT THE COMMITTED ONE. A worktree at HEAD carries
  # the gate as it was committed, so an edit under test would be invisible and
  # the self-test would report on its own predecessor.
  cp "$GATE" "$W/gates/doc-paths.sh"
  # WHAT THE ARMS CHANGE, as one comparable string, and how it goes back. The
  # copy is rewritten after every revert, since checkout restores the committed
  # file over it.
  state() {
    # --ignored, because git reports nothing for a path .gitignore matches and
    # an arm may put its evidence there (arm_private does): without it, a
    # mutation that landed in an ignored file reads as one that did not land.
    git -C "$W" status --porcelain --ignored -- . 2>/dev/null
  }
  restore() {
    # -x, so an ignored file an arm created goes too: plain clean -fd keeps it,
    # and the next arm would start from a tree the last one made.
    git -C "$W" checkout -- . >/dev/null 2>&1
    git -C "$W" clean -fdqx . >/dev/null 2>&1
    cp "$GATE" "$W/gates/doc-paths.sh"
  }
  # ON A TREE THAT FAILS ALREADY, an arm could be refused for the old reason.
  subject=$(cd "$W" && bash gates/doc-paths.sh 2>&1)
  case $subject in
    PASS:*) ;;
    *) echo "NO ANSWER: the tree itself does not pass; fix that first"
       printf '%s\n' "$subject" | tail -3; exit 2 ;;
  esac
  bad=0
  arm() {  # arm <name> <function that breaks the copy> <its own check's line>
    local name=$1 mutate=$2 want=$3 before o rc
    if [ -z "$want" ]; then
      echo "NO ANSWER: the '$name' arm names no line of its own to look for"
      bad=2; return
    fi
    before=$(state)
    if ! "$mutate"; then
      echo "NO ANSWER: the '$name' arm could not run"; bad=2; restore; return
    fi
    if [ "$(state)" = "$before" ]; then
      echo "NO ANSWER: the '$name' arm changed nothing"; bad=2; restore; return
    fi
    o=$(cd "$W" && bash gates/doc-paths.sh 2>&1); rc=$?
    if [ "$rc" -ne 1 ]; then
      echo "FAIL a tree broken in '$name' was not refused (rc $rc)"
      printf '%s\n' "$o" | tail -3 | sed 's/^/     /'
      bad=1
    elif ! printf '%s\n' "$o" | command grep -qF -- "$want"; then
      # A REFUSAL FROM ANOTHER CHECK IS NOT COVERAGE OF THIS ONE.
      echo "FAIL '$name' was refused, but not by the check it targets"
      echo "     nothing in the output said: $want"
      printf '%s\n' "$o" | command grep -E '^(FAIL|  )' | tail -3 | sed 's/^/     /'
      bad=1
    else
      echo "OK   refused: $name"
    fi
    restore
  }
  want() {  # the line this arm's mutation makes ITS OWN check print, no other
    case $1 in
      path)      echo 'no_such_reader.rs' ;;
      variable)  echo 'does not name NIX_NINJA_IMPLICIT_INPUTS_LIMIT' ;;
      link)      echo '(no such file)' ;;
      anchor)    echo 'gives that anchor' ;;
      private)   echo 'only in local/gates; name its directory' ;;
      reachable) echo 'no document links docs/orphan-page.md' ;;
      index)     echo 'README.md does not list docs/newpage.md' ;;
      feature)   echo 'experimental-features replaces the list' ;;
      step)      echo 'step 9 has no step to point at' ;;
      gatelist)  echo 'a block of gates to run leaves out manifest-lock.sh' ;;
      flag)      echo 'docs/cli.md does not name the flag --collect' ;;
      caps)      echo 'a run of capitals in prose' ;;
      table)     echo 'pipe(s) under a header of' ;;
      fence)     echo 'so a block is left open' ;;
      heading)   echo 'at a level that skips' ;;
      untagged)  echo 'a block of commands carries no language tag' ;;
      delivery)  echo 'the spelling the changelog retired' ;;
    esac
  }
  arm_path() {
    echo "A path: ${BT}crates/nix-ninja/src/no_such_reader.rs${BT}." >> "$W/docs/todo.md"
  }
  arm_variable() {
    sed -i 's/NIX_NINJA_IMPLICIT_INPUTS_LIMIT/NIX_NINJA_IMPLICIT_LIMIT/g' "$W/docs/design.md"
  }
  arm_link() {
    echo '[a page that is not there](no-such-page.md)' >> "$W/docs/todo.md"
  }
  arm_anchor() {
    echo '[a heading that is not there](#no-such-heading-anywhere)' >> "$W/docs/todo.md"
  }
  arm_private() {
    mkdir -p "$W/local/gates"
    echo '#!/bin/sh' > "$W/local/gates/only-here.sh"
    echo true >> "$W/local/gates/only-here.sh"
    echo "Only the private corpus has ${BT}only-here.sh${BT}." >> "$W/docs/todo.md"
  }
  arm_reachable() {
    echo '# A page nothing links' > "$W/docs/orphan-page.md"
    echo >> "$W/docs/orphan-page.md"
    echo 'Body.' >> "$W/docs/orphan-page.md"
  }
  arm_index() {
    echo '# A linked page with no index row' > "$W/docs/newpage.md"
    echo >> "$W/docs/newpage.md"
    echo 'Body.' >> "$W/docs/newpage.md"
    echo '[the new page](newpage.md)' >> "$W/docs/todo.md"
  }
  arm_feature() {
    echo 'experimental-features = nix-command flakes' >> "$W/docs/todo.md"
  }
  arm_step() {
    echo 'Then see step 9 for the rest.' >> "$W/README.md"
  }
  arm_gatelist() {
    grep -v '^gates/manifest-lock.sh' "$W/CONTRIBUTING.md" > "$W/c.tmp"
    mv "$W/c.tmp" "$W/CONTRIBUTING.md"
  }
  arm_flag() {
    sed -i 's/--collect/--collected/g' "$W/docs/cli.md"
  }
  arm_caps() {
    echo 'THIS MUST BE SHOUTING.' >> "$W/docs/todo.md"
  }
  arm_table() {
    { echo '| a | b |'; echo '|---|---|'; echo '| one | two | three |'; } >> "$W/docs/todo.md"
  }
  arm_fence() {
    { echo "${BT}${BT}${BT}sh"; echo 'nix build .#example-hello'; } >> "$W/docs/todo.md"
  }
  arm_heading() {
    echo '#### a level that skips' >> "$W/docs/todo.md"
  }
  arm_untagged() {
    { echo "${BT}${BT}${BT}"; echo 'nix build .#example-hello'; echo "${BT}${BT}${BT}"; } >> "$W/docs/todo.md"
  }
  arm_delivery() {
    echo 'A delivery closed here (0.3.143).' >> "$W/docs/todo.md"
  }
  keep_storepath() {
    echo "Built at ${BT}cpijdfbn1d33i44wjjkc0d9qjassqbjj-nix-ninja-task-0.3.143${BT}." \
      >> "$W/docs/todo.md"
  }
  keep_rundir() {
    echo "Kept at ${BT}local/runs/2026-12-23-0.3.143-verify/${BT}." \
      >> "$W/docs/todo.md"
  }
  keep_milestone() {
    echo 'The milestone is 0.3.0 and its tag resolves to one commit.' \
      >> "$W/docs/todo.md"
  }
  # <control>: the text its line must still carry, and the names it adds
  kept() {
    case $1 in
      storepath) echo 'nix-ninja-task-0.3.143 0' ;;
      rundir)    echo '2026-12-23-0.3.143-verify 0' ;;
      milestone) echo 'The milestone is 0.3.0 1' ;;
    esac
  }
  ARMS='path variable link anchor private reachable index feature step
        gatelist flag caps table fence heading untagged delivery'
  for a in $ARMS; do
    arm "$a" "arm_$a" "$(want "$a")"
  done
  # A REFUSAL ALONE IS HALF THE EVIDENCE. Every arm above asks that a broken tree
  # be refused, and a check that refused every page would satisfy all seventeen.
  # So each shape the check must LEAVE ALONE is carried into the copy as well and
  # must pass, and each carries THE SAME TOKEN the delivery arm is refused for:
  # `0.3.143` alone is refused above, and the same `0.3.143` glued in a store
  # path or a run directory is not, so the character before the number is the
  # only difference between the two trees and the lookbehind decides both. A
  # widened STALE reddens the arm and the controls; a narrowed one reddens the
  # arm, which a control-only version of this check would have missed.
  #
  # WHAT A COUNT CANNOT PROVE, said because this paragraph used to claim it
  # could: an exempt shape adds NOTHING to the population, so a gate that never
  # read the line and a gate that read it and exempted it report the same
  # number. The population is asserted at what each shape really adds, 0 for the
  # two glued spellings and 1 for the milestone, so a control rewritten to write
  # something else lands on the wrong number instead of passing. Whether the
  # line was read at all is the delivery arm's question and it answers it.
  #
  # What the milestone's 1 holds is narrower than it looks: STALE reads 0.3.N
  # only for N above zero, so `0.3.0` is exempt by that digit class rather
  # than by context, and the line pins the 1 it really adds to the population. A
  # WIDER class refuses pages everywhere, so the real tree refuses itself and
  # this file stops before a control runs: MEASURED at `[0-9]`, which exits 2
  # at the pre-check. This control is a second witness, not the first.
  base=$(printf '%s\n' "$subject" \
    | command sed -n 's/.*and \([0-9]*\) version name(s) parsed.*/\1/p')
  [ -n "$base" ] || { echo "NO ANSWER: the gate states no version-name population"; exit 2; }
  keep() {  # keep <name> <function that adds a shape the check must exempt>
    local name=$1 mutate=$2 spec marker delta before o rc got
    spec=$(kept "$name"); marker=${spec% *}; delta=${spec##* }
    before=$(state)
    if ! "$mutate"; then
      echo "NO ANSWER: the '$name' control could not run"; bad=2; restore; return
    fi
    if [ "$(state)" = "$before" ]; then
      echo "NO ANSWER: the '$name' control changed nothing"; bad=2; restore; return
    fi
    if ! command grep -qF -- "$marker" "$W/docs/todo.md"; then
      echo "NO ANSWER: the '$name' control did not write the shape it names"
      bad=2; restore; return
    fi
    o=$(cd "$W" && bash gates/doc-paths.sh 2>&1); rc=$?
    got=$(printf '%s\n' "$o" \
      | command sed -n 's/.*and \([0-9]*\) version name(s) parsed.*/\1/p')
    if [ "$rc" -ne 0 ]; then
      echo "FAIL a tree carrying only the '$name' shape was refused (rc $rc)"
      printf '%s\n' "$o" | command grep -E '^(FAIL|  )' | tail -3 | sed 's/^/     /'
      bad=1
    elif [ "$got" != "$((base + delta))" ]; then
      echo "FAIL the '$name' shape counted to ${got:-nothing}, not $((base + delta))"
      bad=1
    else
      echo "OK   exempt: $name (counted $delta name(s))"
    fi
    restore
  }
  KEEPS='storepath rundir milestone'
  for k in $KEEPS; do
    keep "$k" "keep_$k"
  done
  # THE LIST IS A LITERAL AND THE FUNCTIONS ARE NOT, so one defined and never
  # named, or one named and never defined, leaves a check unexercised. The two
  # are compared BY NAME in both directions: equal counts pass over a renamed
  # arm, which a count-only version of this check would have missed.
  for a in $ARMS; do
    declare -F "arm_$a" >/dev/null \
      || { echo "NO ANSWER: '$a' is listed and has no arm function"; bad=2; }
    [ -n "$(want "$a")" ] \
      || { echo "NO ANSWER: '$a' is listed and names no line of its own"; bad=2; }
  done
  for f in $(declare -F | command sed -n 's/^declare -f arm_//p'); do
    printf '%s\n' $ARMS | command grep -qx "$f" \
      || { echo "NO ANSWER: 'arm_$f' is defined and the list does not call it"; bad=2; }
  done
  for k in $KEEPS; do
    declare -F "keep_$k" >/dev/null \
      || { echo "NO ANSWER: '$k' is listed and has no control function"; bad=2; }
    [ -n "$(kept "$k")" ] \
      || { echo "NO ANSWER: '$k' is listed and states no shape or count"; bad=2; }
  done
  for f in $(declare -F | command sed -n 's/^declare -f keep_//p'); do
    printf '%s\n' $KEEPS | command grep -qx "$f" \
      || { echo "NO ANSWER: 'keep_$f' is defined and the list does not call it"; bad=2; }
  done
  [ "$bad" -eq 0 ] \
    && echo "PASS: every broken tree is refused, every exempt shape passes (twenty arms)"
  exit "$bad"
fi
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

# THE PAGE COUNT IS THE POPULATION THE LINK ARM JUDGES, not a floor. It read 19
# while the arm below read 20 and the shape arm 21, and the PASS line called the
# smallest of the three "pages linked". The three differ by decision: `local/` is
# private, `.github/` is a template whose title its host supplies, and
# `vendor-n2/VENDORING.md` is the one page in another project's directory that
# this project writes. The link arm reads that page; the shape arm also reads the
# template, so it prints one more.
pages=$(git ls-files '*.md' \
  | command grep -vE '^(local|\.github)/' \
  | command grep -vP '^vendor-n2/(?!VENDORING\.md)' \
  | command grep -c . || true)
bad=0

# THE POPULATION IS THE NAMES THIS PROJECT OWNS, PLUS THE THREE NIX NAMES IT
# READS FOR ITS OWN BEHAVIOR. The pattern once read `NIX_NINJA_*` alone, so
# `NIX_NINJA_INPUTSPath`, which the task binary reads, was invisible here; a name
# ending in `Path` is the passAsFile form of the name without it, and design.md
# states that as one rule rather than listing what it would produce, so the suffix
# is dropped before the presence check.
#
# THE THREE ARE SPELLED HERE RATHER THAN DERIVED, and the reason is worth knowing
# before adding a fourth. A quoted `NIX_*` name in this tree is not usually a
# read: fifteen of them are arguments to `starts_with` in `unread_by_a_compile`,
# which decides what a lone compile must not carry, and `NIX_CONFIG` is written
# into a task's environment rather than read. So the set of Nix names the DRIVER
# reads is not visible to a pattern, and the trio is a read at the call sites
# (`--store-dir`'s `env =`, `SOCKET_ENV`, `builder_output_names`). A new one is
# added here in the change that reads it. What stays automatic is every name of
# this project's own, which is what the prefix covers.
#
# THE SEVEN NN_ NAMES BELOW ARE READ BY TESTS ALONE: a daemon-socket probe and a
# licenses fixture in the rpc client, and five opt-in fixtures in the task binary.
# They are a read of the two files, not a check, and a name that becomes
# production has to come out of this list by hand.
NIX_NAMES_READ='NIX_STORE NIX_REMOTE NIX_ATTRS_JSON_FILE'
names=$( { git grep -hoE '"(NIX_NINJA_|NN_)[A-Za-z_0-9]+"' -- 'crates/*/src/*.rs' ':!*/tests/*' ':!*_tests.rs'
           printf '%s\n' $NIX_NAMES_READ ; } \
  | tr -d '"' | sed -E 's/Path$//' | sort -u \
  | command grep -vxF -e NN_DAEMON_SOCKET -e NN_LICENSES_OUT -e NN_LICENSES_SOURCE \
      -e NN_OPT_T_INLINE -e NN_OPT_T_FILE -e NN_OPT_T_BAD -e NN_OPT_T_ABSENT)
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
linkout=$(python3 -P - <<'PY'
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


FENCE = BT * 3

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
#
# `vendor-n2/VENDORING.md` IS THIS PROJECT'S, and is the one page in that
# directory that is. MEASURED 2026-12-31, by running this file's revision before
# the change against a control: the link and anchor arms always read it, because
# their population excludes `local/` alone, but this reachability arm and the
# shape arm below did not, so a page linked from the README was outside the rule
# that every page is reachable and that every page's markup parses.
OURS_IN_VENDOR = 'vendor-n2/VENDORING.md'
POP = [p for p in (run('git', 'ls-files', '*.md')
                    + run('git', 'ls-files', '--others', '--exclude-standard', '*.md')).split(NL)
       if p.strip()
       and (p == OURS_IN_VENDOR
            or not p.startswith(('local/', 'vendor-n2/', '.github/')))
       and os.path.isfile(p) and not os.path.islink(p) and not outside(p)]
# A DATED RECORD IS NOT A PAGE A READER BROWSES TO. The standard puts a
# reading test's result at `docs/reports/<subject>-YYYY-MM-DD.md` and exempts
# dated records from this rule, because a link to one goes stale the day the
# next is written. The NAME is what exempts, not the folder, so an undated page
# under `reports/` still has to be reachable.
DATED = re.compile(r'^docs/reports/.+-\d{4}-\d{2}-\d{2}\.md$')
for p in POP:
    if DATED.match(p):
        continue
    if os.path.realpath(p) not in inbound:
        print('  no document links ' + p)
        bad += 1

# EVERY PUBLISHED PAGE IS IN THE README'S INDEX, which is where a reader starts.
# A page reachable only by following a link from somewhere deeper is found by
# somebody already inside the tree. MEASURED 2026-12-31: CODE_OF_CONDUCT.md and
# docs/history/roadmap-record.md were on no row of that table, so a newcomer
# deciding whether to contribute had the conduct page nowhere on the front page.
readme_text = unfence(open('README.md', encoding='utf-8', errors='replace').read())
indexed = set()
for line in readme_text.split(NL):
    for m in re.finditer(r'\]\(([^)\s#]+)', line):
        indexed.add(os.path.normpath(m.group(1).lstrip('./')))
    for m in re.finditer(r'^\[[^\]]+\]:\s*(\S+)', line):
        indexed.add(os.path.normpath(m.group(1).lstrip('./')))
if not indexed:
    print('README.md names no link; the pattern found nothing')
    sys.exit(2)
for p in POP:
    if DATED.match(p) or p == 'README.md':
        continue
    if os.path.normpath(p) not in indexed:
        print('  README.md does not list ' + p)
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


# A PAGE THAT SAYS `repeat steps 1 and 2` POINTS AT ITS OWN STRUCTURE, and the
# failure table under the steps is where those numbers live: insert a step and
# the table sends a reader to the wrong one with nothing to notice.
# MEASURED 2026-12-31: every reference resolved, so this arm is written before
# it had a fault of its own to report rather than after. The referent is the
# PAGE, not the nearest list, because dynamic-deps.md carries four lists and a
# bare `step 2` does not say which. A page that defines no step is not speaking
# about its own and is skipped, which is what keeps the changelog's `the same
# steps with 200 more instructions` out of the population.
D_HEAD = re.compile(r'^#{2,4}\s+Step\s+(\d{1,2})\b')
D_BOLD = re.compile(r'^\*{0,2}Step\s+(\d{1,2})\b')
D_LIST = re.compile(r'^(\d{1,2})\.\s+\S')
ONE = re.compile(r'\s*(\d{1,2})')
SEP = re.compile(r'(\s*,\s*(?:and\s+|or\s+)?|\s+(?:and|or|to)\s+|\s*-\s*)')


def unfenced(d):
    # A step named inside a fenced example is not a reference to this page.
    out, inf = [], False
    for i, line in enumerate(open(d, encoding='utf-8', errors='replace').read().split(NL), 1):
        s = line.lstrip()
        if s.startswith(FENCE) or s.startswith('~~~'):
            inf = not inf
            continue
        if not inf:
            out.append((i, line))
    return out


def step_numbers(rest):
    # The numbers a phrase attaches to the word step: 'steps 4 and 5' -> 4, 5.
    out, p, rest = [], 0, rest.lstrip()
    while True:
        m = ONE.match(rest, p)
        if not m:
            break
        out.append(int(m.group(1)))
        p = m.end()
        sep = SEP.match(rest[p:])
        if not sep or not ONE.match(rest, p + sep.end()):
            break
        p += sep.end()
    return out


steps = 0
for d in docs:
    outside = unfenced(d)
    defined, prev, last = set(), '', None
    for i, line in outside:
        for pat in (D_HEAD, D_BOLD):
            m = pat.match(line)
            if m:
                defined.add(int(m.group(1)))
        m = D_LIST.match(line)
        if m:
            n = int(m.group(1))
            # a numbered line opens a step after a blank, a heading or a closed
            # sentence, or when it continues a run; `used in steps 4 and` followed
            # by a line beginning `5.` is a wrapped sentence, not a sixth step
            opens = (prev.strip() == '' or prev.lstrip().startswith('#')
                     or re.search(r'[.:!?|]\s*$', prev))
            if opens or (last is not None and n == last + 1):
                defined.add(n)
            last = n
        if line.strip():
            prev = line
    if not defined:
        continue
    for i, line in outside:
        if D_HEAD.match(line) or D_BOLD.match(line):
            continue
        for m in re.finditer(r'[Ss]teps?\b', line):
            for n in step_numbers(line[m.end():]):
                steps += 1
                if n not in defined:
                    print('  ' + d + ':' + str(i) + ': step ' + str(n) + ' has no step to point at')
                    bad += 1
if steps == 0:
    print('no reference to a numbered step was read; the pattern found nothing')
    sys.exit(2)

# A PAGE THAT GIVES THE GATES TO RUN HAS AN AUTHORITY, and it is read from the
# workflow rather than written here, the way the feature list above is read from
# the action. MEASURED 2026-12-31: CONTRIBUTING.md listed nine of the ten gates
# CI runs and left out `manifest-lock.sh`, so a contributor following it
# never met the gate that refuses a version bump that moved the manifest and
# not the lock. A block counts as such a list only when it holds at least HALF
# of the set, so an example naming one or two gates is not read as a claim
# about the set and does not have to name the other eight.
CIW = '.github/workflows/ci.yml'
ci_gates = set()
if os.path.isfile(CIW):
    ci_gates = set(re.findall(r'^\s*check ([\w-]+\.sh)',
                             open(CIW, encoding='utf-8', errors='replace').read(), re.M))
if not ci_gates:
    print('  ' + CIW + ' names no gate to compare a page against')
    sys.exit(2)
GATE = re.compile(r'^\s*gates/([\w-]+\.sh)\b')
gate_lists = 0
for d in docs:
    blocks, block, inside = [], None, False
    for line in open(d, encoding='utf-8', errors='replace').read().split(NL):
        if line.strip().startswith(FENCE):
            if inside and block is not None:
                blocks.append(block)
            block = [] if not inside else None
            inside = not inside
            continue
        if inside and block is not None:
            block.append(line)
    if inside and block:
        blocks.append(block)
    for block in blocks:
        named = set()
        for line in block:
            m = GATE.match(line)
            if m:
                named.add(m.group(1))
        if not named or len(named) * 2 < len(ci_gates):
            continue
        gate_lists += 1
        for miss in sorted(ci_gates - named):
            print('  ' + d + ': a block of gates to run leaves out ' + miss)
            bad += 1

if gate_lists == 0:
    print('no block of gate commands was read; the pattern found nothing')
    sys.exit(2)

# EVERY FLAG THE PARSER ACCEPTS HAS TO BE ON THE COMMAND LINE PAGE. cli.rs is
# the authority for that question and the only route that sees the whole set:
# nine flags are `hide = true`, six short and three long, so `--help` omits them
# and the behavioral probe in ninja-flag-surface.sh, which asks what the driver
# ACCEPTS, cannot see them either. MEASURED 2026-12-31: --is-output-derivation,
# --collect and --install were on no page, so a reader of the command line had a
# table of 17 flags that the parser would take 20 of. This comment said "three
# flags are hide = true" until the count was measured, and three is the long
# ones alone.
CLI = 'crates/nix-ninja/src/cli.rs'
if not os.path.isfile(CLI):
    print('  ' + CLI + ' is not there, so no flag set can be read')
    sys.exit(2)
src = open(CLI, encoding='utf-8', errors='replace').read()
flags = set()
for m in re.finditer(r'#\[arg\(([^)]*)\)\]\s*pub (\w+):', src):
    attrs, field = m.group(1), m.group(2)
    for s in re.findall(r"short = '(\w)'", attrs):
        flags.add('-' + s)
    for lo in re.findall(r'long = "([a-z-]+)"', attrs):
        flags.add('--' + lo)
    # A bare `long` takes the field's name, as --system does.
    if re.search(r'\blong\b(?!\s*=)', attrs):
        flags.add('--' + field.replace('_', '-'))
if len(flags) < 15:
    print('  read only ' + str(len(flags)) + ' flag(s) from ' + CLI + '; the parse is wrong')
    sys.exit(2)
text = open('docs/cli.md', encoding='utf-8', errors='replace').read()
for f in sorted(flags):
    if not re.search(r'(?<![\w-])' + re.escape(f) + r'(?![\w-])', text):
        print('  docs/cli.md does not name the flag ' + f)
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
# reformatted here and not judged. VENDORING.md is this project's page and is
# judged with the rest (see OURS_IN_VENDOR above). A page whose title its host
# supplies, a pull request template, may open below H1; every other page states
# its own.
shapeout=$(python3 -P - <<'PY'
import os, re, subprocess, sys

BT = chr(96)
NL = chr(10)
FENCE = BT * 3
# A LINE A READER IS MEANT TO TYPE. A compiler line quoted out of a build log is
# evidence about that log, not an instruction, so no compiler is named here.
CMD = re.compile(r'^\s*(nix|sudo|git|bash|sh|make|cargo|vale|gh|python3|systemctl|s6-svc)\b'
                 r'|^\s*(\$\s+)?\.{1,2}/'
                 r'|^\s*[\w.-]+/[\w./-]*\.sh\b')

# A RUN OF CAPITALS IS HOW A DOCUMENT SHOUTS. This project forbids it in a
# published page, where a reader meets a heading that lost its level, and one
# changelog paragraph and three of its rows did it on 2026-12-31. MEASURED that
# day, with the arm at three words: the only runs left in the tree are the two
# verdicts below, quoted out of a pricer, so the threshold costs no exemption
# beyond them. A code span and a fenced block are exempt, a two-word run is
# outside the arm's claim, and a heading and a table row are read like prose.
CAPS = re.compile(r'\b(?:[A-Z]{2,}[A-Z0-9]*[ ,]+){2,}[A-Z]{2,}[A-Z0-9]*\b')
VERDICTS = ('FREE UNDER THE KNOB', 'MOVED UNDER THE KNOB')
# A DELIVERY HAS ONE NAME, and the changelog states it as 0.2.0-dev.N with the
# count the milestone used. A page that keeps an older spelling sends a reader
# to a name no row carries. The exemption is by SHAPE, not by file: a store path
# or a run directory is the spelling a build was made with, and both arrive
# GLUED to a name, so a token preceded by a letter, a digit, an underscore or a
# hyphen is not read as a delivery name. A BARE NUMBER IN PROSE IS REFUSED EVEN
# WHEN IT NAMES ANOTHER PROJECT, because the retired scheme is the one reading
# this repository gives a bare 0.3.N. The cost is stated rather than hidden: a
# page citing ANOTHER project's 0.3.x is refused when it writes the number the
# way these pages write every other foreign version, space-separated, as in
# `plasma-workspace 6.8.4` or `qemu 11.1.2`, because `openblas 0.3.33` and
# the retired spelling are the same bytes and no rule separates them. What
# passes is the number GLUED to its name, `openblas-0.3.33`, or carrying a tag
# prefix, `openblas v0.3.33`, which is how this tree writes the tag it placed.
# MEASURED 2026-12-31: the record page carried the older spelling in its
# headings and parentheses while the changelog header explained how the two
# mapped onto each other, so a round that added the explanation added the second
# spelling beside it; no page carries a bare one now, so the rule costs nothing
# today and the first citation of a foreign version meets it.
STALE = re.compile(r'(?<![0-9A-Za-z_-])0[.]3[.]([1-9][0-9]*)')
VERSIONED = re.compile(r'(?<![0-9A-Za-z_.-])0[.][0-9]+[.][0-9]+')


def run(*a):
    return subprocess.run(a, capture_output=True, text=True).stdout


ROOT = os.path.realpath('.')


def outside(path):
    # A tracked name can be a symlink to anywhere on the machine: no reader of
    # this repository has that file, and opening it would read the machine.
    # It is also the entry a fifo arrives in, and a fifo blocks.
    rp = os.path.realpath(path)
    return not (rp == ROOT or rp.startswith(ROOT + os.sep))


# `vendor-n2/VENDORING.md` is this project's page and is read like every other
# one; the rest of that directory is n2's own text and is not.
docs = [p for p in (run('git', 'ls-files', '*.md')
                    + run('git', 'ls-files', '--others', '--exclude-standard', '*.md')).split(NL)
        if p.strip()
        and (p == 'vendor-n2/VENDORING.md'
             or not p.startswith(('local/', 'vendor-n2/')))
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


pages, rows, names, bad = 0, 0, 0, 0
for d in docs:
    pages += 1
    heads, hdr, fences, infence, first = [], None, 0, False, None
    ftag, fbody, fat = '', [], 0
    for i, line in enumerate(open(d, encoding='utf-8', errors='replace').read().split(NL), 1):
        s = line.lstrip()
        if s.startswith(FENCE) or s.startswith('~~~'):
            fences += 1
            infence = not infence
            hdr = None
            if infence:
                ftag, fbody, fat = s.lstrip(BT + '~').strip(), [], i
            elif not ftag:
                # A fence with no language tag is output, an error, or a line
                # quoted out of a log, and a reader knows not to type it. One
                # holding commands breaks that reading: it looks like evidence
                # when it is an instruction. MEASURED 2026-12-31: the devstore
                # block in CONTRIBUTING.md was the only one, untagged while both
                # other command blocks in that page say `sh`.
                cmd = next((t for k, t in fbody if t.strip() and CMD.match(t)), None)
                if cmd is not None:
                    print('  ' + d + ':' + str(fat) + ': a block of commands carries no language tag: '
                          + cmd.strip()[:56])
                    bad += 1
            continue
        if infence:
            fbody.append((i, line))
            continue
        for cm in CAPS.finditer(re.sub(BT + '[^' + BT + ']*' + BT, ' ', line)):
            if cm.group(0) not in VERDICTS:
                print('  ' + d + ':' + str(i) + ': a run of capitals in prose: '
                      + cm.group(0)[:56])
                bad += 1
        names += len(VERSIONED.findall(line))
        for sm in STALE.finditer(line):
            print('  ' + d + ':' + str(i) + ': ' + sm.group(0)
                  + ' is a delivery name in the spelling the changelog retired;'
                  + ' its row states 0.2.0-dev.' + sm.group(1))
            bad += 1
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
if pages == 0 or rows == 0 or names == 0:
    print('read ' + str(pages) + ' page(s), ' + str(rows) + ' table row(s) and '
          + str(names) + ' version name(s)')
    sys.exit(2)
print(str(pages) + ' page(s), ' + str(rows) + ' table row(s) and '
      + str(names) + ' version name(s) parsed')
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
