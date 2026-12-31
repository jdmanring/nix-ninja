#!/usr/bin/env bash
# The arms assign their result variables through eval, which shellcheck cannot
# follow.
# shellcheck disable=SC2154
# a placeholder the compiler split must not be placed.
#
# The driver restores the outer-output placeholder in a placed file by a
# byte-for-byte swap of the whole path. gcc 16 at `-march=znver4` copies a
# constant-length literal into a stack buffer as overlapping immediate stores,
# so the path reaches the object in pieces and the swap finds nothing. llvm
# 22.1.8's llvm-config shipped that way on the consumer's compiler route at pin
# 5f0fe07 (`--bindir` printed the placeholder; the real hash was absent) and
# rustc's x.py then failed on a FileCheck path that does not exist.
#
# The driver reads each compile's object as soon as it is built, before a step
# links it (`carries_split_placeholder`). One that holds a placeholder in
# pieces is compiled again with the real outer paths; every other step keeps
# its key. Placement still refuses a file in which a piece is left.
#
# Configuration A, a real one-task build (the defect lives in a placed object,
# which `-t drv` never produces). Needs a builder-rpc-v0 daemon.
#
#   NO ANSWER  plain gcc keeps the path whole (fixture cannot split), or the
#              control driver placed no object, or NN_PIN_REV is unset
#   FAIL       head placed an object carrying placeholder windows, or none, or
#              did not announce the second compile; a program that links the
#              object does not print the real path; or a CONTROL no longer
#              shows the class
#   PASS       control ships residue silently; head compiles the object again,
#              once, and two programs that link it print the real path, which
#              0.2.0-dev.174 refuses to place; a compile's derivation is the same
#              under two output paths when only a link's name holds them
#
# A response-file arm tested the fallback's re-exec (c6040a0) and was retired
# with it.
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
CORES=${NN_GATE_CORES:-8}
PIN=${NN_PIN_REV:-}
[ -n "$PIN" ] || { echo "NO ANSWER: NN_PIN_REV unset; the control arm is mandatory"; exit 2; }
b() { nice -n 10 nix build --cores "$CORES" --extra-experimental-features "$F" \
        --no-link --print-out-paths "$@"; }
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }
SRC=${NN_GATE_SRC:-$REPO}
NN_HEAD=$(b "$SRC#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build for NN_HEAD"; exit 2; }
NN_PIN=$(b "git+file://$REPO?rev=$PIN#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build for NN_PIN"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the nix-ninja-task binary did not build for TASK"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); CC=$(px gcc); GR=$(px gnugrep)
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)

# Same digest the driver uses for output name `out`; it is llvm's placeholder.
PLACEHOLDER=$(python3 -c '
import hashlib
a = b"0123456789abcdfghijklmnpqrsvwxyz"
d = hashlib.sha256(b"nix-ninja-outer-output:out").digest()
print("".join(chr(a[x % 32]) for x in d[:32]))')
FAKE_OUT=/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-fixture-1.0
CFLAGS='-O2 -march=znver4'

D=$(mktemp -d -t nn-split-XXXXXX)
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$D"' EXIT

# windows FILE: how many 8-char windows of the placeholder hash FILE carries.
# Absolute python: the arms replace PATH, and an empty reading once scored as
# a PASS because `[ "" -eq 0 ]` is an error, not a false.
PY=$(command -v python3) || { echo "NO ANSWER: no python3"; exit 2; }
windows() { "$PY" - "$1" "$PLACEHOLDER" <<'EOF'
import sys
d = open(sys.argv[1], "rb").read(); h = sys.argv[2].encode()
print(sum(1 for i in range(len(h) - 7) if h[i:i+8] in d))
EOF
}

# The llvm-config shape: a constant-length copy of a literal naming $out into
# a stack buffer, which gcc emits as immediate stores at this -march.
setup() { # $1 dir $2 plain|rsp; the path rides in config.h or in the .rsp
  mkdir -p "$1/build"
  if [ "${2:-plain}" = rsp ]; then
    : > "$1/build/config.h"
  else
    printf '#define TOOLS_DIR "%s/bin"\n' "$FAKE_OUT" > "$1/build/config.h"
  fi
  cat > "$1/main.c" <<'EOF'
#include <string.h>
#include "config.h"
void sink(char *);
void bindir(void) { char buf[256]; memcpy(buf, TOOLS_DIR, sizeof(TOOLS_DIR)); sink(buf); }
EOF
  if [ "${2:-plain}" = rsp ]; then
    printf 'rule cc\n  command = %s/bin/gcc @$out.rsp\n  rspfile = $out.rsp\n  rspfile_content = %s -I. -DTOOLS_DIR=\\"%s/bin\\" -c $in -o $out\n  deps = gcc\nbuild main.o: cc ../main.c | config.h\n' \
      "$CC" "$CFLAGS" "$FAKE_OUT" > "$1/build/build.ninja"
  else
    printf 'rule cc\n  command = %s/bin/gcc %s -I. -c $in -o $out\n  deps = gcc\nbuild main.o: cc ../main.c | config.h\n' \
      "$CC" "$CFLAGS" > "$1/build/build.ninja"
  fi
}

# FIXTURE CHECK: with the PLACEHOLDER spelled in, plain gcc must lose the whole
# hash, or no restore could ever miss it and the arms cannot differ.
mkdir -p "$D/fx"
printf '#include <string.h>\nvoid sink(char *);\nvoid f(void){char b[256];memcpy(b,"/nix/store/%s-fixture-1.0/bin",sizeof("/nix/store/%s-fixture-1.0/bin"));sink(b);}\n' \
  "$PLACEHOLDER" "$PLACEHOLDER" > "$D/fx/f.c"
"$CC/bin/gcc" $CFLAGS -c "$D/fx/f.c" -o "$D/fx/f.o" || { echo "NO ANSWER: fixture compile failed"; exit 2; }
if command grep -q -a "$PLACEHOLDER" "$D/fx/f.o"; then
  echo "NO ANSWER: gcc $CFLAGS kept the placeholder whole; the fixture cannot split"; exit 2
fi
fxw=$(windows "$D/fx/f.o")
echo "fixture: whole hash absent, $fxw/25 windows present"

export PATH="$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin"
export NIX_NINJA_TASK=$TASK/bin/nix-ninja-task NIX_CONFIG="experimental-features = $F"
export NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 out=$FAKE_OUT
unset NIX_NINJA_RAW_OUTER_PATHS

arm() { # $1 label $2 driver [$3 plain|rsp]; prints rc, windows, fallback seen
  setup "$D/$1" "${3:-plain}"
  # The driver resolves itself on PATH, so each arm's own driver goes first.
  ( cd "$D/$1/build" && PATH="$2/bin:$PATH" nix-ninja main.o ) > "$D/$1.out" 2> "$D/$1.err"; rc=$?
  obj="$D/$1/build/main.o"
  if [ -e "$obj" ]; then w=$(windows "$obj"); else w=none; fi
  case $w in none|[0-9]*) ;; *) echo "NO ANSWER: $1 window count unreadable ('$w')"; exit 2 ;; esac
  fb=$(command grep -c 'rebuilding with real outer paths' "$D/$1.err")
  echo "$1: rc=$rc placed-object-windows=$w fallback-lines=$fb"
  eval "${1}_rc=$rc ${1}_w=$w ${1}_fb=$fb"
}
arm control "$NN_PIN"
arm head "$NN_HEAD"

if [ "$control_w" = none ]; then
  echo "NO ANSWER: the control driver placed no object (rc=$control_rc)"; tail -5 "$D/control.err"; exit 2
fi
if [ "$control_w" -eq 0 ]; then
  echo "FAIL: the control placed a clean object, so the fixture no longer reproduces the class"; exit 1
fi
if [ "$head_w" != none ] && [ "$head_w" -ne 0 ]; then
  echo "FAIL: head placed an object carrying $head_w placeholder windows"; tail -8 "$D/head.err"; exit 1
fi
if [ "$head_rc" -ne 0 ] || [ "$head_w" = none ] || [ "$head_fb" -ne 1 ]; then
  echo "FAIL: head did not compile the object again once and place it (rc=$head_rc, $head_fb announcement(s))"; tail -8 "$D/head.err"; exit 1
fi

# ---- A PROGRAM THAT LINKS THE OBJECT ---------------------------------------
# qemu 11.1.2 (B, 2026-12-23): `util/cutils.c` compares with CONFIG_PREFIX from
# config-host.h, and placement refused the object and the 332 programs that
# link it.
# `static` includes the header on disk that holds the path. `made` includes a
# header another step writes, and only that one includes config.h, so config.h
# is found once the step is built: a different route to the raw inputs. No edge
# declares config.h, as none of qemu's declares config-host.h. Control: b4cfc3c, 0.2.0-dev.174.
LREV=${NN_LINK_CONTROL_REV:-b4cfc3c05acde9ae3f37cab17558644f9e782996}
NN_LCTL=$(b "git+file://$REPO?rev=$LREV#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build for $LREV"; exit 2; }
larm() { # $1 label $2 driver $3 static|made|written|lto|nodeps|whole
  mkdir -p "$D/$1/build"
  printf '#define TOOLS_DIR "%s/bin"\n' "$FAKE_OUT" > "$D/$1/build/config.h"
  header=config.h ; dep='' ; made='' ; flags=$CFLAGS
  finds='  depfile = $out.d
  deps = gcc
'
  if [ "$3" = made ]; then
    header=made.h ; dep=' | made.h'
    made="rule gen
  command = echo '#include \"config.h\"' > \$out
build made.h: gen
"
  fi
  case $3 in written|lto)
    header=made.h ; dep=' | made.h'
    made="rule gen
  command = echo '#define TOOLS_DIR \"$FAKE_OUT/bin\"' > \$out
build made.h: gen
" ;;
  esac
  [ "$3" = lto ] && flags="$CFLAGS -flto"
  case $3 in nodeps|whole) dep=' | config.h'; finds='' ;; esac
  cat > "$D/$1/tools.c" <<EOF
#include <string.h>
#include "$header"
void sink(char *);
void bindir(void) { char buf[256]; memcpy(buf, TOOLS_DIR, sizeof(TOOLS_DIR)); sink(buf); }
EOF
  printf '#include <stdio.h>\nvoid bindir(void);\nvoid sink(char *s) { puts(s); }\nint main(void) { bindir(); return 0; }\n' > "$D/$1/main.c"
  { printf 'rule cc\n  command = %s/bin/gcc %s -I. -c $in -o $out -MD -MF $out.d\n%s' "$CC" "$flags" "$finds"
    printf 'rule link\n  command = %s/bin/gcc %s -I. $in -o $out\n%s' "$CC" "$flags" "$made"
    if [ "$3" = whole ]; then
      printf 'build app: link ../main.c ../tools.c%s\n' "$dep"
    else
      printf 'build tools.o: cc ../tools.c%s\nbuild main.o: cc ../main.c\nbuild app: link main.o tools.o\n' "$dep"
    fi
  } > "$D/$1/build/build.ninja"
  ( cd "$D/$1/build" && PATH="$2/bin:$PATH" nix-ninja app ) > "$D/$1.out" 2> "$D/$1.err"; rc=$?
  said=$("$D/$1/build/app" 2>/dev/null)
  again=$(command grep -c 'rebuilding with real outer paths' "$D/$1.err")
  echo "$1: rc=$rc said='$said' compiled-again=$again"
  eval "${1}_rc=$rc ${1}_again=$again"; eval "${1}_said=\$said"
}
# FOUR STEPS 0.2.0-dev.175 STILL REFUSED. `written`: the step that writes the header
# is given the stand-in, so a second compile read it again. `lto`: the same
# header in a compile that has the real path from the start. `nodeps`: the rule
# has no `deps = gcc`, so its object was not read. `whole`: one command compiles
# and links, and writes no object. Control: 77a8f00, 0.2.0-dev.175.
WREV=${NN_WRITTEN_CONTROL_REV:-77a8f001fc429a857b66c6cb9353d29d602e542f}
NN_WCTL=$(b "git+file://$REPO?rev=$WREV#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build for $WREV"; exit 2; }
for kind in static made written lto nodeps whole; do
  case $kind in static|made) ctl=$NN_LCTL ;; *) ctl=$NN_WCTL ;; esac
  # A compile given the real path from the start is compiled once.
  case $kind in lto) want=0 ;; *) want=1 ;; esac
  larm "ctl_$kind" "$ctl" "$kind"
  larm "head_$kind" "$NN_HEAD" "$kind"
  eval "crc=\$ctl_${kind}_rc hrc=\$head_${kind}_rc hsaid=\$head_${kind}_said hagain=\$head_${kind}_again"
  if [ "$crc" -eq 0 ] || ! command grep -q 'placeholder survived the restore' "$D/ctl_$kind.err"; then
    echo "NO ANSWER: the control did not refuse the $kind program (rc=$crc)"; tail -8 "$D/ctl_$kind.err"; exit 2
  fi
  if [ "$hrc" -ne 0 ] || [ "$hsaid" != "$FAKE_OUT/bin" ] || [ "$hagain" -ne "$want" ]; then
    echo "FAIL: the $kind program: rc=$hrc, printed '$hsaid', compiled again $hagain time(s)"; tail -8 "$D/head_$kind.err"; exit 1
  fi
done

# ---- NO STAND-IN WHERE NOTHING IS PLACED -----------------------------------
# A run that submits its build as an output derivation never holds the results,
# so a stand-in it hands out is shipped. The step must name the real path.
# Control: 0.2.0-dev.175, which writes the stand-in.
standins() { # $1 driver; prints how often the step names the stand-in and the real path
  mkdir -p "$D/submit"
  printf 'rule name\n  command = echo %s/share > $out\nbuild named: name\n' "$FAKE_OUT" > "$D/submit/build.ninja"
  ( cd "$D/submit" && NIX_NINJA_DRV=true PATH="$1/bin:$PATH" nix-ninja -t drv named ) > "$D/submit.json" 2> "$D/submit.err" || return 1
  echo "$(command grep -o "$PLACEHOLDER" "$D/submit.json" | wc -l) $(command grep -oF "$FAKE_OUT" "$D/submit.json" | wc -l)"
}
sctl=$(standins "$NN_WCTL") && shead=$(standins "$NN_HEAD") || { echo "NO ANSWER: no derivation for the submitted step"; tail -5 "$D/submit.err"; exit 2; }
echo "submitted step, stand-in and real path: control=$sctl head=$shead"
case $sctl in [1-9]*' '*) ;; *) echo "NO ANSWER: the control wrote no stand-in into a submitted step"; exit 2 ;; esac
case $shead in '0 '[1-9]*) ;; *) echo "FAIL: a submitted step holds a stand-in nothing swaps back ($shead)"; exit 1 ;; esac

# ---- THE OUTER PATH INSIDE A CONFIGURE-TIME LINK'S OWN NAME ----------------
# qemu's configure fills qemu-bundle/<prefix> with links, and every step carries
# the link list, so all 5,950 steps of qemu 11.1.2 keyed on the package's output
# path. One edge emitted under two output paths must be one derivation, unless
# its command keeps the path: `./bundle/nix/store/...` does, because a path
# inside the build tree is not rewritten (`occurrence_names_the_path`).
# Control: the driver above, which emits two.
nkey() { # $1 driver $2 target $3 outer path; prints the emitted derivation path
  rm -r "$D/nkey" 2>/dev/null; mkdir -p "$D/nkey/build/bundle$3/share"
  printf 'int f(void) { return 0; }\n' > "$D/nkey/a.c"; : > "$D/nkey/icon"
  ln -s ../../../../../../icon "$D/nkey/build/bundle$3/share/icon"
  printf 'rule cc\n  command = %s/bin/gcc -c $in -o $out\n  deps = gcc\nrule name\n  command = echo ./bundle%s/share > $out\nbuild a.o: cc ../a.c\nbuild named: name\n' \
    "$CC" "$3" > "$D/nkey/build/build.ninja"
  ( cd "$D/nkey/build" && out=$3 PATH="$1/bin:$PATH" nix-ninja -t drv "$2" ) > "$D/nkey.json" 2> "$D/nkey.err" || return 1
  command grep -q 'NIX_NINJA_ALIASES' "$D/nkey.json" || return 1
  "$PY" -c 'import json, sys; (k,) = json.load(open(sys.argv[1])); print(k)' "$D/nkey.json"
}
OTHER_OUT=${FAKE_OUT/aaaaaaaa/cccccccc}
for w in "ctl $NN_LCTL" "head $NN_HEAD"; do
  read -r l drv <<< "$w"
  one=$(nkey "$drv" a.o "$FAKE_OUT") && two=$(nkey "$drv" a.o "$OTHER_OUT") && [ -n "$one" ] && [ -n "$two" ] || {
    echo "NO ANSWER: $l emitted no derivation with a link list for a.o"; tail -5 "$D/nkey.err"; exit 2; }
  if [ "$one" = "$two" ]; then eval "k_$l=one"; else eval "k_$l=two"; fi
done
nkey "$NN_HEAD" named "$FAKE_OUT" > /dev/null || { echo "NO ANSWER: head emitted no derivation with a link list for named"; tail -5 "$D/nkey.err"; exit 2; }
kept=$(command grep -c "bundle$FAKE_OUT/share/icon=" "$D/nkey.json")
echo "link names, derivations under two output paths: control=$k_ctl head=$k_head; kept by the step that names the path: $kept"
[ "$k_ctl" = two ] || { echo "NO ANSWER: the control does not key on the link names"; exit 2; }
[ "$k_head" = one ] || { echo "FAIL: a compile keys on the output path through a configure-time link's name"; exit 1; }
[ "$kept" -ge 1 ] || { echo "FAIL: a step that names the output path lost it from its links"; exit 1; }

# ---- A WHOLE PLACEHOLDER INSIDE A COMPRESSED DEBUG SECTION -----------------
# gstreamer 1.28.9 (B, 2026-12-14): config.h's LIBDIR literal reached
# `.debug_info` whole, `--compress-debug-sections=zlib` hid it from the
# restore, and the inflating residue scan refused libgstreamer-1.0.so. Fixture:
# the literal in config.h under `-g3 -gz=zlib`, which puts the macro text in a
# zlib `.debug_macro`. Control: c8eddf2, the parent of the fix, which refuses
# the object; head must place it with the real path inside the inflated
# section and no placeholder window anywhere.
ZREV=${NN_ZDEBUG_CONTROL_REV:-c8eddf23f356c6c48c985bd8bf6c17729164beec}
NN_ZCTL=$(b "git+file://$REPO?rev=$ZREV#nix-ninja") || { echo "NO ANSWER: the nix-ninja binary did not build for $ZREV"; exit 2; }
inflated() { # FILE NEEDLE: placeholder windows and NEEDLE count over raw bytes and every inflated zlib section
  "$PY" - "$1" "$PLACEHOLDER" "$2" <<'EOF'
import sys, struct, zlib
b = open(sys.argv[1], "rb").read(); h = sys.argv[2].encode(); n = sys.argv[3].encode()
parts = [b]
shoff, = struct.unpack_from("<Q", b, 0x28); es, cnt = struct.unpack_from("<HH", b, 0x3a)
for i in range(cnt):
    s = struct.unpack_from("<IIQQQQIIQQ", b, shoff + i * es)
    if s[2] & 0x800 and b[s[4]:s[4] + 4] == b"\x01\x00\x00\x00":
        parts.append(zlib.decompress(b[s[4] + 24:s[4] + s[5]]))
print(sum(1 for p in parts for i in range(len(h) - 7) if h[i:i+8] in p), sum(p.count(n) for p in parts), len(parts) - 1)
EOF
}
zarm() { # $1 label $2 driver
  mkdir -p "$D/$1/build"
  printf '#define LIBDIR "%s/lib"\n' "$FAKE_OUT" > "$D/$1/build/config.h"
  printf '#include <stdlib.h>\n#include <string.h>\n#include "config.h"\nchar *libdir(void) { return strdup(LIBDIR); }\n' > "$D/$1/main.c"
  printf 'rule cc\n  command = %s/bin/gcc -O2 -g3 -gz=zlib -I. -c $in -o $out\n  deps = gcc\nbuild main.o: cc ../main.c | config.h\n' "$CC" > "$D/$1/build/build.ninja"
  ( cd "$D/$1/build" && PATH="$2/bin:$PATH" nix-ninja main.o ) > "$D/$1.out" 2> "$D/$1.err"; rc=$?
  obj="$D/$1/build/main.o"
  if [ -e "$obj" ]; then r=$(inflated "$obj" "$FAKE_OUT"); else r="none none none"; fi
  set -- "$1" $r
  echo "$1: rc=$rc windows=$2 real=$3 compressed-sections=$4 residue-named=$(command grep -c 'placeholder survived the restore' "$D/$1.err")"
  eval "${1}_rc=$rc ${1}_w=$2 ${1}_real=$3 ${1}_z=$4"
}
zarm zcontrol "$NN_ZCTL"
zarm zhead "$NN_HEAD"
if [ "$zcontrol_rc" -eq 0 ] || ! grep -q 'placeholder survived the restore' "$D/zcontrol.err"; then
  echo "NO ANSWER: $ZREV did not refuse the compressed-section fixture (rc=$zcontrol_rc), so it does not model the class"; tail -5 "$D/zcontrol.err"; exit 2
fi
if [ "$zhead_rc" -ne 0 ] || [ "$zhead_w" = none ]; then
  echo "FAIL: head did not place the object whose placeholder sits in a compressed debug section (rc=$zhead_rc)"; tail -8 "$D/zhead.err"; exit 1
fi
if [ "$zhead_z" -lt 1 ] || [ "$zhead_w" -ne 0 ] || [ "$zhead_real" -lt 1 ]; then
  echo "FAIL: head's placed object: compressed sections=$zhead_z, placeholder windows=$zhead_w, real path=$zhead_real"; exit 1
fi
echo "PASS: the control ships $control_w placeholder windows silently; head compiles the object again and ships none; two programs that link it print the real path where $LREV refuses them, and four more where $WREV does; a submitted step names the real path; a compile does not key on the output path in a configure-time link's name; a placeholder inside a compressed debug section is restored there ($zhead_real real path(s), $zhead_z compressed section(s)) where $ZREV refused the object"
