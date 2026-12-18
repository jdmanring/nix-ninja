#!/usr/bin/env bash
# A LINK OR ARCHIVE SHEDS THE HEADERS AND SOURCES A PHONY EXPANSION REACHES.
#
# `link_filter_drops`, gated by `is_pure_link`, decides per file a phony
# expansion reaches whether a link or archive carries it: a generated header
# or source is dropped (qtwebengine's `libhid.a` carried 32,334 inputs for an
# archive of one object), while an object, a linker script and anything else
# a linker can open stay. A unit test pins the function and none pins the
# call; this gate reads the emission.
#
# Five edges share one order-only phony world (gen.h, gen.cc, gen.o,
# gen.map, gen.inc):
#   app      a link            drops gen.h and gen.cc, keeps gen.o, gen.map
#                              and gen.inc (an ld script's INCLUDE)
#   app16    the same link through a version-suffixed, target-prefixed
#            spelling (`x86_64-unknown-linux-gnu-gcc-16`) drops the same
#   libm.a   GN's archive form drops gen.h and gen.cc, keeps gen.o, gen.map
#            (`ar -T -r -c -s -D`: the `-c` is not a compile)
#   stdinc   a link line with `-x c` and a bare `-` (stdin) may include
#            a header: keeps all (the `-x` negative arm)
#   tool     cc tool.c -o tool keeps all: it compiles, so it may read a
#                              header (the predicate's negative arm)
#
# SECONDS AND NO SANDBOX: `-t drv` resolves rather than builds. Configuration
# A. Blanket off (NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0), so only the phony
# expansion can carry the files.
#
# THE CONTROL is the parent of the commit that added `fn link_filter_drops`
# (`NN_LINK_CONTROL_REV` overrides): it must carry all five on every edge, or
# the fixture does not model the class.
#   PASS       head: app, app16 and libm.a H0C0O1M1I1, stdinc and tool
#              H1C1O1M1I1; control all H1C1O1M1I1
#   FAIL       any other reading
#   NO ANSWER  (exit 2) a drive failed or emitted no single derivation
set -u
store_find() {  # NEVER GLOB /nix/store; stream it and stop at the first hit
  find /nix/store -maxdepth 1 -name "$1" ! -name '*.drv' -print 2>/dev/null |
    while IFS= read -r d; do
      [ -e "$d${2:-}" ] && { printf '%s\n' "$d${2:-}"; break; }
    done
}

FEAT='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
b() { nice -n 10 nix build --cores 8 --extra-experimental-features "$FEAT" \
        --no-link --print-out-paths "$@"; }
px() { b --impure --expr "let f = builtins.getFlake \"$REPO\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

if [ -n "${NN_LINK_CONTROL_REV:-}" ]; then
  CTL_REV=$(git -C "$REPO" rev-parse "$NN_LINK_CONTROL_REV") || exit 2
else
  ADD=$(git -C "$REPO" log --reverse --format=%H -S'fn link_filter_drops' -- crates/nix-ninja/src/task.rs | head -1)
  [ -n "$ADD" ] || { echo "NO ANSWER: no commit adds fn link_filter_drops (shallow clone?)"; exit 2; }
  CTL_REV=$(git -C "$REPO" rev-parse "$ADD^") || exit 2
fi
SRC=${NN_GATE_SRC:-$REPO}
NN=$(b "$SRC#nix-ninja") || { echo "NO ANSWER: the driver did not build"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the task binary did not build"; exit 2; }
CTL_NN=$(b "git+file://$REPO?rev=$CTL_REV#nix-ninja") || { echo "NO ANSWER: the control driver did not build"; exit 2; }
CTL_TASK=$(b "git+file://$REPO?rev=$CTL_REV#nix-ninja-task") || { echo "NO ANSWER: the control task binary did not build"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); CC=$(px gcc)
NIXP=$(store_find '*nix-2*' /bin)
NIXP=${NIXP%/bin}
if [ -z "$NIXP" ] || [ ! -x "$NIXP/bin/nix" ]; then
  NIXP=$(b --impure --expr "(builtins.getFlake \"$REPO\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)
fi
for t in "$CU" "$BASH" "$PE" "$CC" "$NIXP"; do
  [ -n "$t" ] || { echo "NO ANSWER: a tool did not resolve"; exit 2; }
done

D=$(mktemp -d -t nn-linkfilter-XXXXXX)
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$D"' EXIT
mkdir -p "$D/src" "$D/build" "$D/bin"
# The version-suffixed, target-prefixed spelling a compiler wrapper ships:
# a link naming it must be seen as a link. It is the same gcc, under a name
# the driver's exact list did not hold before link_tool_word.
ln -s "$CC/bin/gcc" "$D/bin/x86_64-unknown-linux-gnu-gcc-16"
printf 'int main(void){return 0;}\n' > "$D/src/main.c"
printf 'int main(void){return 0;}\n' > "$D/src/tool.c"
printf 'seed\n' > "$D/src/seed"
cat > "$D/build/build.ninja" <<'NINJA'
rule gen
  command = cp $in $out
rule cc
  command = gcc -MD -MQ $out -MF $out.d -o $out -c $in
  deps = gcc
  depfile = $out.d
rule link
  command = gcc -o $out $in -Wl,--version-script=gen.map
rule alink
  command = rm -f $out && ar -T -r -c -s -D $out $in
rule cclink
  command = gcc -o $out $in
rule link16
  command = x86_64-unknown-linux-gnu-gcc-16 -o $out $in -Wl,--version-script=gen.map
rule stdinc
  command = gcc -x c - -o $out $in
build gen.h: gen ../src/seed
build gen.cc: gen ../src/seed
build gen.o: gen ../src/seed
build gen.map: gen ../src/seed
build gen.inc: gen ../src/seed
build world: phony gen.h gen.cc gen.o gen.map gen.inc
build main.o: cc ../src/main.c
build app: link main.o || world
build app16: link16 main.o || world
build libm.a: alink main.o || world
build stdinc: stdinc main.o || world
build tool: cclink ../src/tool.c || world
NINJA

# drive <driver> <taskbin> <target> <json out>; status is the driver's
drive() {
  ( cd "$D/build"
    PATH="$1/bin:$2/bin:$D/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin" \
    NIX_NINJA_TASK="$2/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
    "$1/bin/nix-ninja" -t drv "$3" > "$4" 2>"$4.err"
  )
}

# read_drv <json>: "H<gen.h>C<gen.cc>O<gen.o>M<gen.map>I<gen.inc>" from the
# input tokens' build paths (`<path>:<build path>:<rel>`); nothing if unparseable
read_drv() {
  python3 - "$1" <<'PY'
import json, sys
try:
    j = json.load(open(sys.argv[1]))
    (e,) = j.values()
    toks = e["env"].get("NIX_NINJA_INPUTS", "").split()
except Exception:
    sys.exit(0)
built = {t.split(":")[1] for t in toks if t.count(":") >= 2}
print("".join(f"{k}{int(n in built)}" for k, n in
              (("H", "gen.h"), ("C", "gen.cc"), ("O", "gen.o"), ("M", "gen.map"),
               ("I", "gen.inc"))))
PY
}

fails=0
for arm in head ctl; do
  if [ $arm = head ]; then dn=$NN; dt=$TASK; else dn=$CTL_NN; dt=$CTL_TASK; fi
  for tgt in app app16 libm.a stdinc tool; do
    out="$D/$arm-${tgt%.a}.json"
    drive "$dn" "$dt" "$tgt" "$out" || {
      echo "NO ANSWER: the $arm drive of $tgt exited non-zero"; tail -3 "$out.err"; exit 2; }
    r=$(read_drv "$out")
    [ -n "$r" ] || { echo "NO ANSWER: the $arm drive of $tgt emitted no single derivation"; exit 2; }
    case "$arm:$tgt" in
      head:app|head:app16|head:libm.a) want=H0C0O1M1I1 ;;
      *) want=H1C1O1M1I1 ;;
    esac
    printf '%-5s %-7s %s (want %s)\n' "$arm" "$tgt" "$r" "$want"
    [ "$r" = "$want" ] || fails=1
  done
done
echo "control $CTL_REV"
[ $fails = 0 ] || { echo "FAIL: a link or archive carried a phony header or source, dropped what a linker opens, or the control did not carry the world"; exit 1; }
echo "PASS: links and archives shed phony headers and sources and keep objects and scripts; a compile-and-link keeps all"
