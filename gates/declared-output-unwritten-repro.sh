#!/usr/bin/env bash
# A declared output the command never writes.
#
# ninja does not check that an output exists after its command. A task has to
# deliver what its edge declares, so an absent output fails it by name, except
# where the command shows which file it writes instead.
#
# raptor2's shape MUST succeed: the edge declares `turtle_parser.tab.c` and
# runs `bison -o turtle_parser.c`, the next edge declares turtle_parser.c and
# turtle_parser.h and rewrites the first in place, a third pair does the same
# with a header flex writes undeclared, and the compile names the parser by
# its absolute path. The compile fails unless it reads the REWRITTEN parser.
#
# The same absent output from a command that says nothing about it MUST fail
# with "declared output ... was not written by the command".
#
# The sibling shape that MUST succeed: a custom TARGET (cmake's stamp
# output under CMakeFiles/) with a BYPRODUCT the command never writes.
# doxygen's check_git_repository writes generated_src/git_state only on
# a run that finds the previous run's product, and real ninja tolerates
# the absent byproduct because the edge re-runs every build. A compile
# reads the byproduct the command does write, so this half also shows a
# READ byproduct passes when it is there. An install-shaped edge names the
# target's phony, as CMake's install steps name a directory's `all`: that
# orders it and reads nothing, so git_state stays tolerated.
#
# The third half MUST FAIL: hipify's shape, a custom target whose script
# leaves unwritten a source a compile reads. An empty stand-in would let
# the compile succeed on nothing, so the task refuses it by name.
#
# Configuration A, seconds. Needs a builder-rpc-v0 daemon.
#   PASS    the raptor2 chain builds from the rewritten parser and header
#           AND the plain edge fails with "declared output ... was not written"
#           AND the custom-target edge builds with both outputs placed
#           AND the hipify-shaped compile fails, its custom target naming
#           the unwritten source a later step reads
#   FAIL    any half (NN_GATE_SRC at a revision before the required-output
#           list is the control for the third: its compile builds)
#   --control <rev>   expects the canonicalize wording (any rev before
#                     41de370) and does not run the custom-target half
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CORES=${NN_GATE_CORES:-8}
b() { nice -n 10 nix build --cores "$CORES" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

CONTROL_REV=""
[ "${1:-}" = "--control" ] && CONTROL_REV=${2:?--control needs a revision}
SRC=${NN_GATE_SRC:-$REPO}
if [ -n "$CONTROL_REV" ]; then
  W=$(mktemp -d -t nn-declout-wt-XXXXXX)
  git -C "$REPO" worktree add -q --detach "$W" "$CONTROL_REV" || exit 1
  GIT=$(command -v git)
  trap '"$GIT" -C "$REPO" worktree remove --force "$W" >/dev/null 2>&1 || true' EXIT
  SRC=$W; echo "control: driver and task binary built from $CONTROL_REV"
fi

NN=$(b "$SRC#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build for NN"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the nix-ninja-task binary did not build for TASK"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); CC=$(px gcc); GR=$(px gnugrep); BISON=$(px bison); FLEX=$(px flex); PERL=$(px perl)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

D=$(mktemp -d -t nn-declout-XXXXXX); S=$D/src; mkdir -p "$S/src" "$D/build/src"
# ONE EXIT TRAP CARRIES BOTH CLEANUPS: bash keeps only the last one armed, so a
# second trap here once dropped the control worktree removal armed above. Each
# action ends `|| true` because errexit applies inside the trap, and git is the
# path resolved above because PATH no longer holds it when the trap runs.
trap '[ "${KEEP:-}" = 1 ] || rm -rf "$D" || true; [ -z "${W:-}" ] || "$GIT" -C "$REPO" worktree remove --force "$W" >/dev/null 2>&1 || true' EXIT
cat > "$S/src/turtle_parser.y" <<'EOF'
%{
int yylex(void){return 0;} void yyerror(const char*s){(void)s;}
%}
%token X
%%
start: X | ;
%%
#ifndef FIXED_TURTLE_PARSER_C
#error the parser an earlier edge wrote, not the rewritten one
#endif
EOF
cat > "$S/src/turtle_lexer.l" <<'EOF'
%option noyywrap nounput noinput
%option header-file="turtle_lexer.h"
%%
a return 1;
%%
EOF
# Each rewrite adds a macro the compile demands.
cat > "$S/fix.pl" <<'EOF'
my $f = shift; open(my $i, '<', $f) or die "$f: $!"; my @l = <$i>; close $i;
my $m = uc($f); $m =~ s{.*/}{}; $m =~ s/\W/_/g;
if (shift) { print "#define FIXED_$m 1\n", @l; exit 0; }
rename($f, "$f.bak"); open(my $o, '>', $f) or die "$f: $!"; print $o "#define FIXED_$m 1\n", @l;
EOF
cat > "$S/src/use.c" <<EOF
#include "turtle_parser.h"
#include "turtle_lexer.h"
#ifndef FIXED_TURTLE_LEXER_H
#error the lexer header flex wrote, not the rewritten one
#endif
EOF
sed -i '1i %defines' "$S/src/turtle_parser.y"
B=$D/build/src
cat > "$D/build/build.ninja" <<EOF
rule COMMAND
  command = cd $B && \$COMMAND
rule CCP
  command = gcc -I$B -c \$in -o \$out
build src/turtle_parser.tab.c | $B/turtle_parser.tab.c: COMMAND $S/src/turtle_parser.y
  COMMAND = bison -o $B/turtle_parser.c $S/src/turtle_parser.y
build src/tables_tgt: phony src/turtle_parser.tab.c
build src/turtle_parser.c src/turtle_parser.h | $B/turtle_parser.c $B/turtle_parser.h: COMMAND src/tables_tgt
  COMMAND = perl $S/fix.pl $B/turtle_parser.c
build src/turtle_lexer.t | $B/turtle_lexer.t: COMMAND $S/src/turtle_lexer.l
  COMMAND = flex -o $B/turtle_lexer.t $S/src/turtle_lexer.l
build src/flex_tgt: phony src/turtle_lexer.t
build src/turtle_lexer.c src/turtle_lexer.h | $B/turtle_lexer.c $B/turtle_lexer.h: COMMAND src/flex_tgt
  COMMAND = perl $S/fix.pl $B/turtle_lexer.t 1 > $B/turtle_lexer.c && perl $S/fix.pl $B/turtle_lexer.h 1 > $B/t && mv $B/t $B/turtle_lexer.h
build src/parser.o: CCP $B/turtle_parser.c || src/tables_tgt src/turtle_parser.c src/turtle_parser.h
build src/use.o: CCP $S/src/use.c || src/tables_tgt src/turtle_parser.c src/turtle_parser.h src/flex_tgt src/turtle_lexer.c src/turtle_lexer.h
build src/plain.tab.c: COMMAND
  COMMAND = echo > $B/plain.c
EOF
cd "$D/build"
export PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$BISON/bin:$FLEX/bin:$PERL/bin"
export NIX_NINJA_TASK=$TASK/bin/nix-ninja-task NIX_CONFIG="experimental-features = $F"
set +e
if [ -z "$CONTROL_REV" ]; then
  nix-ninja src/parser.o src/use.o > "$D/chain.log" 2>&1; crc=$?
  if [ $crc -ne 0 ] || [ ! -f src/use.o ] || [ ! -f src/parser.o ]; then
    echo "FAIL: the raptor2 chain rc=$crc"; grep -E "ABORTED|not written|error|refused" "$D/chain.log" | head -5; exit 1
  fi
fi
nix-ninja src/plain.tab.c > "$D/build.log" 2>&1; brc=$?
set -e
[ $brc -ne 0 ] || { echo "FAIL: an edge that never writes its declared output built (rc=0)"; exit 1; }
# The message is in the TASK's log, not the driver's.
msg=""
for drv in $(grep -oE '/nix/store/[a-z0-9]{32}-ninja-build(-[^"/ ]*)?\.drv' "$D/build.log" | sort -u); do
  msg="$msg$(nix log "$drv" 2>/dev/null | grep -E 'declared output|canonicalize' || true)"
done
if [ -n "$CONTROL_REV" ]; then
  case "$msg" in *"canonicalize(src/plain.tab.c)"*) echo "CONTROL PASS: $CONTROL_REV names canonicalize, not the output"; exit 0;; esac
  echo "CONTROL FAILED: expected the canonicalize wording at $CONTROL_REV, got: $msg"; exit 1
fi
case "$msg" in
  *"declared output src/plain.tab.c was not written by the command"*) ;;
  *) echo "FAIL: task message was: ${msg:-<none found>}"; exit 1;;
esac
# doxygen's shape: stamp plus a byproduct the command does not write.
mkdir -p "$D/build/generated_src" "$D/build/libversion/CMakeFiles"
cat >> "$D/build/build.ninja" <<EOF
rule CUSTOM_COMMAND
  command = \$COMMAND
rule CC
  command = gcc -x c -c \$in -o \$out
build libversion/CMakeFiles/check_git generated_src/gitversion.cpp generated_src/git_state: CUSTOM_COMMAND
  COMMAND = cd $D/build && echo 'int v;' > generated_src/gitversion.cpp
build libversion/check_git: phony libversion/CMakeFiles/check_git generated_src/gitversion.cpp generated_src/git_state
build libversion/gitversion.o: CC generated_src/gitversion.cpp || libversion/check_git
build libversion/CMakeFiles/install.util: CUSTOM_COMMAND libversion/check_git
  COMMAND = true
EOF
set +e
nix-ninja libversion/check_git > "$D/build2.log" 2>&1; brc2=$?
set -e
if ! { [ $brc2 -eq 0 ] && [ -f generated_src/gitversion.cpp ] && [ -f generated_src/git_state ] && [ ! -s generated_src/git_state ]; }; then
  echo "FAIL: custom-target half rc=$brc2 gitversion=$([ -f generated_src/gitversion.cpp ] && echo yes || echo no) git_state=$([ -f generated_src/git_state ] && echo yes || echo no)"; grep -E "ABORTED|not written|error" "$D/build2.log" | head -3; exit 1
fi
# hipify's shape: the script writes the header and not the source.
mkdir -p "$D/build/units/CMakeFiles"
cat >> "$D/build/build.ninja" <<EOF
build units/CMakeFiles/hipify units/scale.hip units/scale.h: CUSTOM_COMMAND
  COMMAND = cd $D/build && echo '/* h */' > units/scale.h
build units/hipify: phony units/CMakeFiles/hipify units/scale.hip units/scale.h
build units/scale.o: CC units/scale.hip || units/hipify
EOF
set +e
nix-ninja units/scale.o > "$D/build3.log" 2>&1; brc3=$?
set -e
msg3=""
for drv in $(grep -oE '/nix/store/[a-z0-9]{32}-ninja-build(-[^"/ ]*)?\.drv' "$D/build3.log" | sort -u); do
  msg3="$msg3$(nix log "$drv" 2>/dev/null | grep -F 'which a later step reads' || true)"
done
case "$brc3:$msg3" in
  0:*) echo "FAIL: hipify half built (rc=0): the compile read an empty stand-in for units/scale.hip"; exit 1;;
  *"did not write units/scale.hip, which a later step reads"*) ;;
  *) echo "FAIL: hipify half rc=$brc3 without the required-output message: ${msg3:-<none found>}"; grep -E "ABORTED|error" "$D/build3.log" | head -3; exit 1;;
esac
echo "PASS: an unwritten declared output is named as such by the task binary; a bison run's parser and a flex run's header reach the edge that rewrites them, and the compiles read the rewritten ones; a custom target's unwritten byproduct is created empty unless a later step reads it"; exit 0
