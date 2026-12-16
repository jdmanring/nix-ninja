#!/usr/bin/env bash
# The CALL SITES of the Hugging Face ports, which their unit tests cannot reach:
# a unit test pins `passed_env_names`, `needs_no_chroot`, `task_desc` and
# `command_with_prelude`, and stays green when the driver stops calling them
# with the right arguments or the task stops calling them at all.
#
# Usage:  hf-port-wiring.sh [BASE_REV [HEAD_TREE]]
#   BASE_REV   a revision WITHOUT the ports: the control that proves the
#              description and blanket fixtures reach their code. Default
#              d0d9028 (0.3.159), the last release before them; a revision
#              built from git, never a store path, so a collect cannot void it.
#   HEAD_TREE  checkout to check; default: the tree this script lives in
# Run under local/with-nix-lock, beside no other nix work. Configuration A.
#
# Arms (each names its control; a control that does not hold is NO ANSWER):
#   W1 NIX_NINJA_PASSTHROUGH_ENV and NIX_NINJA_PASS_ENV both forward, together
#        ctl: unlisted, absent
#   W2 NIX_NINJA_TASK_PRELUDE is forwarded and is an input   ctl: unset, absent
#   W3 --allow-host-commands lifts the sandbox on a host-program step only
#        ctl: flag off on that step; flag on for a step running no host program
#   W4 a description naming the build dir is emitted relative
#        ctl: the base driver emits it absolute
#   W5 a real build: the prelude's value reaches the command's output, and a
#        prelude that fails (last command `false`, which only the step's
#        `|| exit 1` turns into a failure) fails the step
#   W6 --system sets the emitted platform     ctl: unset, the host's
#   W7 a real build: a step whose `cd` target holds no input runs under a
#        prelude         ctl: the same step builds without one
#   W8 the blanket drops an unnamed CMakeCache.txt and keeps config.h
#        ctl: the base driver carries both
# NOT driven here: the store-path pattern and the NIX_BUILD_TOP default (unit
# tests only), and the later-pass record's new fields.
# Exit: 0 every arm PASS, 1 any FAIL, 2 NO ANSWER.
set -uo pipefail
say() { printf '%s\n' "$*"; }
die() { say "NO ANSWER: $*"; exit 2; }
FAILS=0
pass() { say "PASS  $*"; }
fail() { say "FAIL  $*"; FAILS=$((FAILS + 1)); }

BASE_REV=${1:-d0d90286b922b2519fcbdc8145e607dcfc295de1}
GATES=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# The tree this script lives in: walk up to Cargo.toml, so the published copy
# (gates/) and the private symlink (local/gates/) both find the repository root.
HEAD_TREE=${2:-$(cd "$GATES" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)}
[ -f "$HEAD_TREE/Cargo.toml" ] || die "head tree $HEAD_TREE has no Cargo.toml"
REPO=$(cd "$(git -C "$HEAD_TREE" rev-parse --path-format=absolute --git-common-dir)/.." && pwd)
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
: "${TMPDIR:=/tmp}"
D=$(mktemp -d "$TMPDIR/nn-wiring.XXXXXX") || die "no scratch dir"
WT=$D/base-tree
cleanup() { git -C "$REPO" worktree remove --force "$WT" 2>/dev/null; rm -rf "$D"; }
trap cleanup EXIT
nb() { nix build --extra-experimental-features "$F" --no-link --print-out-paths "$@" 2>>"$D/nix-build.err"; }

git -C "$REPO" worktree add --detach --quiet "$WT" "$BASE_REV" || die "cannot check out $BASE_REV"
say "base   $(git -C "$WT" rev-parse --short HEAD)"
say "head   tree at $HEAD_TREE ($(git -C "$HEAD_TREE" rev-parse --short HEAD))"
DRV_BASE=$(nb "$WT#nix-ninja" | tail -1)
DRV_HEAD=$(nb "$HEAD_TREE#nix-ninja" | tail -1)
TASK=$(nb "$HEAD_TREE#nix-ninja-task" | tail -1)
px() { nb --impure --expr "let f=builtins.getFlake \"git+file://$HEAD_TREE\"; p=f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
CU=$(px coreutils); SH=$(px bash); PE=$(px patchelf)
NIXP=""
for p in $(nb --impure --expr "(builtins.getFlake \"git+file://$HEAD_TREE\").inputs.nix.packages.\${builtins.currentSystem}.default"); do
  [ -x "$p/bin/nix" ] && { NIXP=$p; break; }
done
for spec in "base driver:$DRV_BASE" "head driver:$DRV_HEAD" "task:$TASK" "coreutils:$CU" "bash:$SH" "nix:$NIXP"; do
  [ -d "${spec#*:}" ] || die "${spec%%:*} did not build: $(tail -5 "$D/nix-build.err")"
done
GATE_PATH="$CU/bin:$SH/bin:$NIXP/bin:$TASK/bin:$PE/bin"

# Prelude scripts, added to the store the way a build passes one.
printf 'export WIRED_FROM_PRELUDE=from-prelude\n' > "$D/prelude-ok.sh"
printf 'false\n' > "$D/prelude-bad.sh"
PRE_OK=$(nix store add-file "$D/prelude-ok.sh" 2>>"$D/nix-build.err") || die "cannot add the prelude to the store"
PRE_BAD=$(nix store add-file "$D/prelude-bad.sh" 2>>"$D/nix-build.err") || die "cannot add the failing prelude"

B=$D/proj/build
mkdir -p "$B"
# The description carries the absolute build dir, as CMake's custom commands do.
cat > "$B/build.ninja" <<NINJA
rule gen
  command = sh -c 'printf "%s\\\\n" "\$\${WIRED_FROM_PRELUDE:-unset} \$\${WIRED:-unset}" > \$out'
  description = Generating $B/\$out
rule hostgen
  command = /usr/bin/true && touch \$out
rule cdgen
  command = cd $B/sub/dir && touch $B/\$out
build wired.txt: gen
build host.txt: hostgen
build cd.txt: cdgen
NINJA
# Configure leftovers no edge declares, for the blanket arm (W8).
printf 'CMAKE_BUILD_TYPE:STRING=\n' > "$B/CMakeCache.txt"
printf '#define WIRED 1\n' > "$B/config.h"

emit() { # emit DRIVER TARGET [ARG|NAME=VALUE ...]: -t drv JSON on stdout; NAME=VALUE join env, --x are args
  local drv=$1 tgt=$2; shift 2
  local envs=() args=()
  for a in "$@"; do case $a in --*) args+=("$a") ;; *) envs+=("$a") ;; esac; done
  ( cd "$B" && env -i HOME="$D" PATH="$drv/bin:$GATE_PATH" NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
      NIX_CONFIG="experimental-features = $F" "${envs[@]}" \
      "$drv/bin/nix-ninja" "${args[@]}" -t drv "$tgt" 2>>"$D/emit.err" )
}
# The derivation object(s) in an emission, whatever wrapper the JSON has.
envkey() { jq -r --arg k "$1" '[.. | objects | select(has("env")) | .env[$k] // empty] | first // empty'; }
# Input sources by STORE NAME: current derivation JSON lists them without the
# store prefix, older JSON with it; compare names, never full paths.
srcs()   { jq -r '[.. | objects | select(has("env")) | (.inputSrcs // .inputs.srcs // [])] | flatten | .[]' | sed 's|^.*/||'; }
args()   { jq -r '[.. | objects | select(has("env")) | .args // []] | flatten | .[]'; }
need() { [ -n "$1" ] || die "empty emission for $2: $(tail -3 "$D/emit.err")"; printf '%s' "$1" | jq -e . >/dev/null || die "emission for $2 is not JSON"; }

# W1
E=$(emit "$DRV_HEAD" wired.txt NIX_NINJA_PASSTHROUGH_ENV=WIRED NIX_NINJA_PASS_ENV=OTHER WIRED=hello OTHER=there); need "$E" W1
C=$(emit "$DRV_HEAD" wired.txt WIRED=hello OTHER=there); need "$C" W1-ctl
[ -z "$(printf '%s' "$C" | envkey WIRED)$(printf '%s' "$C" | envkey OTHER)" ] || die "W1 control: a variable reached the task without being listed"
[ "$(printf '%s' "$E" | envkey WIRED) $(printf '%s' "$E" | envkey OTHER)" = "hello there" ] \
  && pass "W1 both lists forward their names in one run" \
  || fail "W1 WIRED=[$(printf '%s' "$E" | envkey WIRED)] OTHER=[$(printf '%s' "$E" | envkey OTHER)]"

# W2
E=$(emit "$DRV_HEAD" wired.txt NIX_NINJA_TASK_PRELUDE="$PRE_OK"); need "$E" W2
[ -z "$(printf '%s' "$C" | envkey NIX_NINJA_TASK_PRELUDE)" ] || die "W2 control: a prelude reached the task while unset"
if [ "$(printf '%s' "$E" | envkey NIX_NINJA_TASK_PRELUDE)" = "$PRE_OK" ] && printf '%s' "$E" | srcs | grep -xF "${PRE_OK##*/}" >/dev/null; then
  pass "W2 the prelude is forwarded and is a task input"
else printf '%s' "$E" | jq -c --arg p "${PRE_OK##*/}" '[paths(type == "string" and contains($p))]' | sed "s/^/  W2 the prelude path appears at: /"; fail "W2 prelude env [$(printf '%s' "$E" | envkey NIX_NINJA_TASK_PRELUDE)], input present: $(printf '%s' "$E" | srcs | grep -cxF "${PRE_OK##*/}")"; fi

# W3
EH=$(emit "$DRV_HEAD" host.txt --allow-host-commands); need "$EH" W3
CH=$(emit "$DRV_HEAD" host.txt); need "$CH" W3-ctl-off
CW=$(emit "$DRV_HEAD" wired.txt --allow-host-commands); need "$CW" W3-ctl-nohost
[ -z "$(printf '%s' "$CH" | envkey __noChroot)" ] || die "W3 control: sandbox lifted without the flag"
[ -z "$(printf '%s' "$CW" | envkey __noChroot)" ] || fail "W3 the flag lifted the sandbox on a step running no host program"
[ "$(printf '%s' "$EH" | envkey __noChroot)" = 1 ] && pass "W3 --allow-host-commands lifts the sandbox on the host step only" || fail "W3 __noChroot absent on the host step with the flag"

# W4
EB=$(emit "$DRV_BASE" wired.txt); need "$EB" W4-ctl
printf '%s' "$EB" | args | grep -F "Generating $B/wired.txt" >/dev/null || die "W4 control: the base driver did not emit the absolute description; the fixture does not reach it"
E=$(emit "$DRV_HEAD" wired.txt); need "$E" W4
if printf '%s' "$E" | args | grep -F "$B" >/dev/null; then fail "W4 the head emission still names $B"
elif printf '%s' "$E" | args | grep -xF -- "--description=Generating wired.txt" >/dev/null; then pass "W4 the description is emitted relative"
else fail "W4 no relative description in args: $(printf '%s' "$E" | args | grep -i generat)"; fi

# W5: real builds on A.
run() { # run PRELUDE TARGET: build TARGET (PRELUDE empty: none), print rc
  rm -f "$B/$2"
  ( cd "$B" && env -i HOME="$D" PATH="$DRV_HEAD/bin:$GATE_PATH" NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
      NIX_CONFIG="experimental-features = $F" ${1:+NIX_NINJA_TASK_PRELUDE="$1"} \
      "$DRV_HEAD/bin/nix-ninja" "$2" >>"$D/run.log" 2>&1 ); echo $?
}
rc_bad=$(run "$PRE_BAD" wired.txt)
rc=$(run "$PRE_OK" wired.txt)
if [ "$rc_bad" = 0 ]; then fail "W5 a failing prelude did not fail the step (rc 0)"
elif [ "$rc" = 0 ] && [ "$(cat "$B/wired.txt" 2>/dev/null)" = "from-prelude unset" ]; then
  pass "W5 the prelude's value reaches the command, and a failing prelude fails the step"
else fail "W5 rc=$rc output [$(cat "$B/wired.txt" 2>/dev/null)]: $(tail -5 "$D/run.log")"; fi

# W6
ES=$(emit "$DRV_HEAD" wired.txt --system=aarch64-linux); need "$ES" W6
sys() { jq -r '[.. | objects | select(has("env")) | .system // empty] | first // empty'; }
E6=$(emit "$DRV_HEAD" wired.txt); need "$E6" W6-ctl
[ "$(printf '%s' "$E6" | sys)" = x86_64-linux ] || die "W6 control: the unflagged emission is not x86_64-linux: [$(printf '%s' "$E6" | sys)]"
[ "$(printf '%s' "$ES" | sys)" = aarch64-linux ] && pass "W6 --system sets the emitted platform" || fail "W6 system [$(printf '%s' "$ES" | sys)]"

# W7: the cd target sub/dir holds no input, so only the task creates it.
rc_ctl=$(run "" cd.txt)
[ "$rc_ctl" = 0 ] || die "W7 control: the cd step fails without a prelude (rc $rc_ctl); the fixture is broken: $(tail -5 "$D/run.log")"
rm -rf "$B/sub"
rc=$(run "$PRE_OK" cd.txt)
[ "$rc" = 0 ] && [ -f "$B/cd.txt" ] && pass "W7 a cd step whose target holds no input runs under a prelude" || fail "W7 rc=$rc: $(tail -5 "$D/run.log")"

# W8
EB8=$(emit "$DRV_BASE" wired.txt); need "$EB8" W8-ctl
printf '%s' "$EB8" | srcs | grep -x '.*-CMakeCache.txt' >/dev/null && printf '%s' "$EB8" | srcs | grep -x '.*-config.h' >/dev/null \
  || die "W8 control: the base blanket does not carry both CMakeCache.txt and config.h; the fixture does not reach the blanket"
E8=$(emit "$DRV_HEAD" wired.txt); need "$E8" W8
if printf '%s' "$E8" | srcs | grep -x '.*-CMakeCache.txt' >/dev/null; then fail "W8 the head blanket still carries CMakeCache.txt"
elif printf '%s' "$E8" | srcs | grep -x '.*-config.h' >/dev/null; then pass "W8 the blanket drops CMakeCache.txt and keeps config.h"
else fail "W8 the head blanket lost config.h too"; fi

say "configuration A"
if [ "$FAILS" = 0 ]; then echo "PASS: every wiring arm holds (W1-W8)"; else echo "FAIL: $FAILS arm(s)"; exit 1; fi
