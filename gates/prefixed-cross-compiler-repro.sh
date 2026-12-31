#!/usr/bin/env bash
# A cross compiler named by store PATH under its target PREFIX.
#
# abduco-static on configuration B, the consumer's static musl set: autotools
# configure compiles through the consumer's cc shim as a `deps = gcc` edge
#
#   .../x86_64-unknown-linux-musl-gcc-wrapper-16.2.0/bin/x86_64-unknown-linux-musl-gcc -c -o ./conf102-1-1.o ./conf102-1-1.c
#
# A cross stdenv ships its compiler only under the target prefix, so the PATH
# the driver runs under carries no bare `cc`. The prefixed name matched no
# `TOOLCHAIN_TOOLS` entry, the object output then implied a PATH lookup of
# `cc` (`cc_lookup_is_implied`), and the edge was refused with "`cc` is not on
# PATH, and this task names a compiler or binutils program", though it asks
# PATH for nothing.
#
# The compiler is a stub in a store path this gate adds itself (a gate input
# must survive a collect): `<store>/bin/x86_64-unknown-linux-musl-gcc`, a
# `/bin/sh` script writing `ran <its own path>` to its `-o` operand, which
# the building arms read back, so a PASS means the task ran the named program
# from its inputs and did not merely leave a file behind; a real
# cross gcc would cost a toolchain build and decide nothing more.
#
# Four readings, no `cc` anywhere on PATH:
#   subject   the absolute prefixed spelling BUILDS and writes the object.
#   bare      the same name as the command's bare program, the stub's bin on
#             the driver's PATH (a ninja cross build naming its compiler by
#             name), BUILDS: emission resolves the program and carries it.
#   negative  the bare name inside `sh -c`, the stub still on the driver's
#             PATH, is still REFUSED: the sandbox would look it up on a PATH
#             that does not carry it. An unconditional fix fails here.
#   control   the driver at NN_PFX_REV (default 0.2.0-dev.152, `b3ba367`) refuses
#             both building spellings; if it does not, the fixture does not
#             model the class and the gate answers NO ANSWER.
#
# Configuration A, a minute with binaries cached. Needs a builder-rpc-v0 daemon.
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CORES=${NN_GATE_CORES:-8}
b() { nice -n 10 nix build --cores "$CORES" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

SRC=${NN_GATE_SRC:-$REPO}
NN=$(b "$SRC#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the nix-ninja-task binary did not build"; exit 2; }
CTL_REV=$(git -C "$REPO" rev-parse "${NN_PFX_REV:-b3ba367}") || exit 2
CTL_NN=$(b "git+file://$REPO?rev=$CTL_REV#nix-ninja") || { echo "NO ANSWER: the control driver did not build"; exit 2; }
CTL_TASK=$(b "git+file://$REPO?rev=$CTL_REV#nix-ninja-task") || { echo "NO ANSWER: the control task binary did not build"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); GR=$(px gnugrep)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)
for t in "$CU" "$BASH" "$PE" "$GR" "$NIXP"; do
  [ -n "$t" ] || { echo "NO ANSWER: a tool did not resolve"; exit 2; }
done

D=$(mktemp -d -t nn-pfxcc-XXXXXX)
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$D"' EXIT
T=x86_64-unknown-linux-musl-gcc
mkdir -p "$D/stub/bin"
cat > "$D/stub/bin/$T" <<'SH'
#!/bin/sh
while [ $# -gt 0 ]; do [ "$1" = -o ] && { printf 'ran %s\n' "$0" > "$2"; exit 0; }; shift; done
exit 1
SH
chmod +x "$D/stub/bin/$T"
STUB=$(nix --extra-experimental-features "$F" store add-path --name nn-gate-musl-gcc-stub "$D/stub") \
  || { echo "NO ANSWER: the stub compiler could not be added to the store"; exit 2; }

# fixture <dir> <program spelling>
fixture() {
  mkdir -p "$1"
  printf 'int main(void){return 0;}\n' > "$1/conf102-1-1.c"
  printf 'rule cc\n  command = %s -c -o ./conf102-1-1.o ./conf102-1-1.c\n  deps = gcc\nbuild conf102-1-1.o: cc conf102-1-1.c\n' "$2" > "$1/build.ninja"
}
# drive <driver> <task> <dir> [-t drv]: no compiler anywhere on PATH
drive() {
  ( cd "$3" && env -i HOME="$D" PATH="${PATHX:+$PATHX:}$1/bin:$2/bin:$NIXP/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
      NIX_NINJA_TASK="$2/bin/nix-ninja-task" NIX_CONFIG="experimental-features = $F" \
      NIX_NINJA_NO_BUILD_DIR_SCAN=1 NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
      "$1/bin/nix-ninja" ${4:+"$4" "$5"} conf102-1-1.o > "$3/out" 2> "$3/err" )
}
REFUSAL="is not on PATH, and this task names a compiler"

fixture "$D/subject" "$STUB/bin/$T";            drive "$NN" "$TASK" "$D/subject";  SRC_RC=$?
fixture "$D/bare" "$T";             PATHX=$STUB/bin drive "$NN" "$TASK" "$D/bare";     BARE_RC=$?
fixture "$D/negative" "sh -c '$T"; sed -i "/command =/s|conf102-1-1.c\$|conf102-1-1.c'|" "$D/negative/build.ninja"
PATHX=$STUB/bin drive "$NN" "$TASK" "$D/negative"; NEG_RC=$?
fixture "$D/control" "$STUB/bin/$T";            drive "$CTL_NN" "$CTL_TASK" "$D/control" -t drv; CTL_RC=$?
fixture "$D/control-bare" "$T";     PATHX=$STUB/bin drive "$CTL_NN" "$CTL_TASK" "$D/control-bare" -t drv; CTLB_RC=$?
refused() { command grep -c "$REFUSAL" "$1/err"; }
built() { [ -s "$1/conf102-1-1.o" ] && command grep -q "^ran .*/$T\$" "$1/conf102-1-1.o" && echo yes || echo no; }
echo "subject rc=$SRC_RC object=$(built "$D/subject"); bare rc=$BARE_RC object=$(built "$D/bare"); negative rc=$NEG_RC refused=$(refused "$D/negative"); control($CTL_REV) rc=$CTL_RC refused=$(refused "$D/control"), bare rc=$CTLB_RC refused=$(refused "$D/control-bare")"
command grep -q "sh -c 'x86_64-unknown-linux-musl-gcc -c -o ./conf102-1-1.o ./conf102-1-1.c'" "$D/negative/build.ninja" \
  || { echo "NO ANSWER: the negative fixture did not quote its command as intended"; exit 2; }

if [ "$CTL_RC" -eq 0 ] || [ "$(refused "$D/control")" -lt 1 ] || [ "$CTLB_RC" -eq 0 ] || [ "$(refused "$D/control-bare")" -lt 1 ]; then
  echo "NO ANSWER: $CTL_REV does not refuse both prefixed spellings, so the fixture does not model the class"
  tail -3 "$D/control/err" "$D/control-bare/err"; exit 2
fi
if [ "$NEG_RC" -eq 0 ] || [ "$(refused "$D/negative")" -lt 1 ]; then
  echo "FAIL: a prefixed compiler named bare inside sh -c is not refused, though the sandbox PATH carries no such program"
  tail -3 "$D/negative/err"; exit 1
fi
for arm in subject bare; do
  if [ "$(built "$D/$arm")" != yes ]; then
    if command grep -q "$REFUSAL" "$D/$arm/err"; then
      echo "FAIL: a cross compiler named under its target prefix ($arm spelling) is refused for want of cc"; exit 1
    fi
    echo "NO ANSWER: the $arm arm failed without the refusal"; tail -3 "$D/$arm/err"; exit 2
  fi
done
echo "PASS: a cross compiler named by store path under its target prefix builds with no cc on PATH, as the bare program builds too, and a bare name inside sh -c is still refused"
exit 0
