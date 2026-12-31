#!/usr/bin/env bash
# A built file that the package replaces between two runs is what later steps
# read, as it is with ninja.
#
# nixpkgs' libcamera 0.8.0 builds its signing key, a random one, puts a fixed
# key over it, and builds the rest. The second run took the step of the key from
# the record, and every reader got the random key. Each case here runs twice or
# three times under real ninja and under the driver, with the same edits in
# between, and every file of the build directory has to read the same:
#   key     the first run builds only the key
#   all     the first run builds everything, so each reader has a record
#   target  the second run asks for the replaced file itself
#   newer   an input of the key is touched after the replacement
#   edited  an input of the key is changed after the replacement
#   old     the replacement carries an old time, as `cp -p` from a store does
#   restat  so it does, and the rule has `restat`: ninja then keeps the file
#   pair    one of a step's two files is replaced
#   both    so it is, and the step has to run again: neither file may stay
#   object  the object of a compile with `deps = gcc` is replaced; ninja's record
#           of its headers is older than that file, so ninja makes it again
#   depfile the object of a compile with a depfile alone is replaced
#   header  so it is, and a header that only the depfile named is changed
#   middle  a file made of another built file is replaced
#   fed     so it is, and the file it is made of has to be built again
#   left    configure left a file at the place of the key
#   dir     a file in a directory that one step writes as a whole is replaced
#   dirgone so it is, and another file of the directory is taken out
#   dirmade so it is, and the step has to run again
#   before  an input of the key is touched, and then the key is replaced
#   part    a run of one target comes between the replacement and the next full run
#   link    the replacement is a link to a file elsewhere
#   taken   configure left a file at the place of the key, and the key is taken out
#   takenpart  so it is, and a run of another target comes before the next full run
#   conf    configure writes a file again that a step only declares
#   again   configure runs again and every command is another; outside a build only,
#           since a package's graph stays from one run to the next
#   dirnew  so it does, a file in the directory is replaced and its step runs again
#   none    nothing is replaced; the second run has to reuse every step
#
# Each case runs as outside a build, and as inside one, where a run follows the
# record of the one before it (NIX_NINJA_RESOLVE_CACHE=0 stands in for that).
# NN_GATE_KEEP=1 leaves the directories and the logs.
#
#   gates/replaced-output-repro.sh <driver-bin>
#
# CONTROL: as inside a build, the 0.2.0-dev.186 driver fails the cases key, all, target,
# pair, depfile, middle and left, and 0.2.0-dev.187 dir and dirgone. As outside one,
# 0.2.0-dev.187 fails all of these, again and dirnew.
set -euo pipefail
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
NN=${1:?usage: replaced-output-repro.sh <driver-bin>}
[ -x "$NN" ] || { echo "not executable: $NN" >&2; exit 2; }

b() { nice -n 10 nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
TASK=${NN_GATE_TASK:-$(b "$REPO#nix-ninja-task")}
CC=$(px gcc); BU=$(px binutils); CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); GR=$(px gnugrep); NI=$(px ninja); FI=$(px findutils)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

TOP=$(mktemp -d -t nn-replaced-XXXXXX); [ -n "${NN_GATE_KEEP:-}" ] || trap 'chmod -R u+w "$TOP" 2>/dev/null; rm -rf "$TOP"' EXIT
SEED=$(date +%s%N)

run() { # run TOOL [TARGET]
  local tool=$1; shift
  if [ "$tool" = ninja ]; then "$NI/bin/ninja" "$@"; else
    env -i HOME="$HOME" PATH="$NIXP/bin:$CC/bin:$BU/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$FI/bin:$TASK/bin:$(dirname "$NN")" \
      NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" NIX_CONFIG="extra-experimental-features = $F" \
      NIX_NINJA_RESOLVE_CACHE=$TRUST NIX_NINJA_MATERIALIZE_ALL=1 "$NN" "$@"; fi >> "$LOG" 2>&1
}
by_hand() { sleep 1.1; echo "by hand" > "$TOP/new"; mv -f "$TOP/new" "$1"; sleep 1.1; }
drive() { # drive CASE TOOL
  # Beside the build directory: a step is given what lies in it.
  LOG=$TOP/$1/$2.log
  mkdir -p "$TOP/$1/$2"; cd "$TOP/$1/$2"
  echo "$SEED" > in.txt
  echo "#define SEED \"made of $SEED\"" > use.h
  printf '#include "use.h"\nconst char seed[] = SEED;\n' > use.c
  # An output that configure writes and its own step leaves alone.
  echo "by configure" > conf.txt; touch -d '1 minute ago' conf.txt
  cat > build.ninja <<'N'
rule gen
  command = echo "made of $$(cat in.txt)" > $out
rule two
  command = echo "a of $$(cat in.txt)" > a.txt && echo "b of $$(cat in.txt)" > b.txt
rule cat
  command = cat $in > $out
rule own
  command = test -e in.txt
rule tree
  command = mkdir -p $out && cat in.txt > $out/one && cat in.txt > $out/two
rule read
  command = head -n 9 $$(find pages -type f | sort) > $out
rule cc
  command = gcc -MD -MF $out.d -c $in -o $out
  depfile = $out.d
  deps = gcc
rule cc_plain
  command = gcc -MD -MF $out.d -c $in -o $out
  depfile = $out.d
rule said
  command = grep -aoE "(made of|by hand)[ a-z0-9]*" $in > $out
build key.txt: gen in.txt
build use.o: cc use.c
build said.txt: said use.o
build plain.o: cc_plain use.c
build heard.txt: said plain.o
build a.txt b.txt: two in.txt
build use.txt: cat key.txt
build top.txt: cat use.txt
build both.txt: cat a.txt b.txt
  restat = 1
build keys: phony key.txt
build named.txt: cat in.txt | keys
build pages: tree in.txt
build read.txt: read pages
build conf.txt: own in.txt
build all: phony top.txt both.txt named.txt said.txt heard.txt read.txt conf.txt
default all
N
  case $1 in
    key)    run "$2" key.txt && by_hand key.txt && run "$2" && run "$2" ;;
    all)    run "$2" && by_hand key.txt && run "$2" && run "$2" ;;
    target) run "$2" && by_hand key.txt && run "$2" key.txt && run "$2" ;;
    newer)  run "$2" && by_hand key.txt && touch in.txt && run "$2" ;;
    edited) run "$2" && by_hand key.txt && echo "edited $SEED" > in.txt && run "$2" ;;
    old)    run "$2" && by_hand key.txt && touch -d @1 key.txt && run "$2" ;;
    restat) run "$2" && by_hand both.txt && touch -d @1 both.txt && run "$2" && run "$2" ;;
    pair)   run "$2" && by_hand a.txt && run "$2" && run "$2" ;;
    both)   run "$2" && by_hand a.txt && echo "edited $SEED" > in.txt && run "$2" && run "$2" ;;
    object) run "$2" && by_hand use.o && run "$2" && run "$2" ;;
    depfile) run "$2" && by_hand plain.o && run "$2" && run "$2" ;;
    header) run "$2" && by_hand plain.o && echo "#define SEED \"made of new $SEED\"" > use.h && run "$2" ;;
    middle) run "$2" && by_hand use.txt && run "$2" && run "$2" ;;
    fed)    run "$2" && by_hand use.txt && echo "edited $SEED" > in.txt && run "$2" && run "$2" ;;
    left)   echo "by configure" > key.txt && run "$2" && by_hand key.txt && run "$2" && run "$2" ;;
    dir)    run "$2" && by_hand pages/one && run "$2" && run "$2" ;;
    dirgone) run "$2" && by_hand pages/one && mv pages/two "$TOP/$1/$2.two" && run "$2" && run "$2" ;;
    dirmade) run "$2" && by_hand pages/one && echo "edited $SEED" > in.txt && run "$2" && run "$2" ;;
    before) run "$2" && sleep 1.1 && touch in.txt && by_hand key.txt && run "$2" && run "$2" ;;
    part)   run "$2" && by_hand key.txt && run "$2" use.txt && run "$2" && run "$2" ;;
    link)   run "$2" && by_hand "$TOP/$1/$2.mine" && ln -sf "$TOP/$1/$2.mine" key.txt && run "$2" && run "$2" ;;
    taken)  echo "by configure" > key.txt && run "$2" && rm key.txt && run "$2" && run "$2" ;;
    takenpart) echo "by configure" > key.txt && run "$2" && rm key.txt && run "$2" read.txt && run "$2" ;;
    conf)   run "$2" && by_hand conf.txt && run "$2" && run "$2" ;;
    again)  run "$2" && sed -i 's/made of \$\$/made again of $$/' build.ninja && run "$2" && run "$2" ;;
    dirnew) run "$2" && by_hand pages/one && echo "edited $SEED" > in.txt && sed -i 's/made of \$\$/made again of $$/' build.ninja && run "$2" && run "$2" ;;
    none)   run "$2" && { cat .nix-ninja-state/*/made.v1 > "$TOP/none/first.$2" 2>/dev/null; run "$2"; } ;;
  esac || { echo "  $1: $2 failed"; grep -v "progress\|stats" "$LOG" | tail -12; return 1; }
  { head -v -n 9 -- *.txt; [ ! -d pages ] || (cd pages && head -v -n 9 -- *); } > "$TOP/$1.$2"
}

bad=0
CASES="key all target newer edited old restat pair both object depfile header middle fed left dir dirgone dirmade before part link taken takenpart conf again dirnew none"
for c in $CASES; do
  drive "$c" ninja || { echo "NO ANSWER: ninja itself did not build the case $c"; exit 2; }
  for as in outside inside; do
    case $c.$as in again.inside | dirnew.inside) continue ;; esac
    TRUST=1; [ "$as" = outside ] || TRUST=0
    drive "$c" "$as" || { bad=1; continue; }
    if diff "$TOP/$c.ninja" "$TOP/$c.$as" > "$TOP/diff"; then echo "  $c, $as a build: as with ninja"; else
      echo "  $c, $as a build: ninja (<) and the driver (>) leave different files"; sed 's/^/    /' "$TOP/diff"; bad=1; fi
  done
done
grep -q "by hand" "$TOP/all.ninja" && ! grep -q "by hand" "$TOP/newer.ninja" \
  || { echo "NO ANSWER: ninja does not tell the cases apart, so they ask nothing"; exit 2; }
again=$(grep -o "later-pass reused [0-9]* task(s), derived [0-9]* fresh, [0-9]* fallback, [0-9]* stale" "$TOP/none/inside.log" | tail -1)
[ "$again" = "later-pass reused 13 task(s), derived 0 fresh, 0 fallback, 0 stale" ] \
  || { echo "  none: the second run did not reuse every step: ${again:-no report}"; bad=1; }
# Nor may a run with nothing changed derive a step otherwise than the first did.
steps() { cat "$@" | grep -a '^/nix' | cut -f 1,7; }
[ "$(steps "$TOP/none/first.outside" | wc -l)" = 13 ] || { echo "NO ANSWER: the record does not name the 13 steps"; exit 2; }
moved=$({ steps "$TOP/none/first.outside"; steps "$TOP/none/outside/.nix-ninja-state"/*/made.v1; } | sort | uniq -u | wc -l)
[ "$moved" = 0 ] || { echo "  none, outside a build: $moved step(s) came out otherwise in the second run"; bad=1; }
for as in outside inside; do
  grep -q "key.txt was replaced since an earlier run placed it, and is kept" "$TOP/all/$as.log" \
    || { echo "  all, $as a build: nothing says that the replaced file is kept"; bad=1; }
done
# `O` marks a place where configure's own file was: without it the case `left`
# is the case `all` once more.
grep -q '^O .* key.txt$' "$TOP"/left/inside/.nix-ninja-state/*/placed.v1 \
  || { echo "NO ANSWER: the driver has no record that configure left the key"; exit 2; }
last=$(grep "later-pass reused" "$TOP/all/inside.log" | tail -1)
case $last in *"derived 0 fresh, 0 fallback, 0 stale: "*"; re-derived 0: "*) ;;
  *) echo "  all: the run after the next one derived a reader again: ${last:-no report}"; bad=1 ;; esac
[ "$bad" = 0 ] && { echo "PASS: a built file that was replaced is what later steps read"; exit 0; }
echo "FAIL: a built file that was replaced is not what later steps read"; exit 1
