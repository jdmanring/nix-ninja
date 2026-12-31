#!/usr/bin/env bash
# Does a reader's output survive the wiring and reach the emitted derivation?
#
# This is the layer between a reader's unit test and the PACKAGE, and it is the
# one nobody had measured. The unit tests drive `swig_referenced_paths` and
# `msgfmt_its_referenced_paths` directly, so they prove the reader can produce a
# spelling. They do not prove the driver KEEPS it: a candidate goes through
# `rebase_post_cd`, then two absolute-path filters (`starts_with(store_dir)`
# and `!same_project_tree`), and an ABSOLUTE spelling is dropped in silence -
# the reader looks fixed and the task still fails. Until this
# gate no instrument exercised that.
#
# What this asserts. Run the driver's `-t drv` over a fixture whose edge carries
# only the declared file, and read NIX_NINJA_INPUTS on the emitted derivation.
# The reader's target must appear there, at a RELATIVE spelling. The PIN's
# driver is the control: it carries the declared file and not the target, so a
# run that passes here and at the pin would mean the fixture was already
# carrying the file another way and says nothing.
#
# What a run costs the machine: it BUILDS the driver and task binary at HEAD
# and at every control revision (`b ...#nix-ninja`), and realises a dozen
# nixpkgs tool packages and this tree's `nix` input (`px`, `NIXP`). Warm, those
# come from the store or the cache in minutes; on a host without them it
# compiles them, so a window for this gate is a build window, not an
# evaluation one.
#
# Seconds and no sandbox: `-t drv` RESOLVES rather than builds, so this is a
# resolution-level instrument. It says the derivation carries the input; a real
# package build is still the number that decides. Two arms, one per reader,
# each scored against its own pin control.
#
#   PASS       both targets carried here and absent at the pin
#   FAIL       a target is not carried, or the pin carries it (fixture wrong)
#   NO ANSWER  a drive failed for a reason other than the class
set -u

FEAT='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
b() { nice -n 10 nix build --cores 8 --extra-experimental-features "$FEAT" \
        --no-link --print-out-paths "$@"; }
# THE CONTROL IS A REVISION WITHOUT THE READERS (`0a35a39`), built by revision.
# It was two literal store paths (37672a4's pair); the 2026-10-01 collect took
# them and the arm answered NO ANSWER from then on, so a path is not a control.
CTL_REV=$(git -C "$REPO" rev-parse "${NN_READER_CONTROL_REV:-37672a4}") || exit 2
PIN_DRV=${NN_PIN_DRV:-$(b "git+file://$REPO?rev=$CTL_REV#nix-ninja")}
PIN_TASK=${NN_PIN_TASK:-$(b "git+file://$REPO?rev=$CTL_REV#nix-ninja-task")}
# THE READER-WITHOUT-DEFERRAL CONTROL IS aaefd48: the qrc reader is present
# and the deferral is absent, so silence there isolates the deferral as the
# delta rather than the reader. Pinned by revision like the pin pair.
AAE_REV=$(git -C "$REPO" rev-parse "${NN_AAE_REV:-aaefd48}") || exit 2
AAE_DRV=${NN_AAE_DRV:-$(b "git+file://$REPO?rev=$AAE_REV#nix-ninja")}
AAE_TASK=${NN_AAE_TASK:-$(b "git+file://$REPO?rev=$AAE_REV#nix-ninja-task")}
# ARM 34's control is the parent of a343cbf, the commit that put the gcc
# toolchain wrappers on the emitted PATH; both controls above contain it.
GAR_REV=$(git -C "$REPO" rev-parse "${NN_GAR_REV:-a343cbf^}") || exit 2
GAR_DRV=${NN_GAR_DRV:-$(b "git+file://$REPO?rev=$GAR_REV#nix-ninja")}
GAR_TASK=${NN_GAR_TASK:-$(b "git+file://$REPO?rev=$GAR_REV#nix-ninja-task")}
# ARM 18d's control is the parent of 0256459, the commit that carries an
# over-cap autogen plan dir's include closure; there the edge is refused.
AGC_REV=$(git -C "$REPO" rev-parse "${NN_AGC_REV:-0256459^}") || exit 2
AGC_DRV=${NN_AGC_DRV:-$(b "git+file://$REPO?rev=$AGC_REV#nix-ninja")}
AGC_TASK=${NN_AGC_TASK:-$(b "git+file://$REPO?rev=$AGC_REV#nix-ninja-task")}
# ARMS 39 AND 40 share a control: the parent of 5a02e3d, the first of the two
# tree readers, so neither reader is present. NOT the pin pair: 37672a4's
# `-t drv` refuses a two-output edge ("2 targets were requested; name one
# target"), and arm 39's fixture is the two-output edge wayland's is, so the
# pin cannot read it at all (2026-12-10).
TRR_REV=$(git -C "$REPO" rev-parse "${NN_TRR_REV:-5a02e3d^}") || exit 2
TRR_DRV=${NN_TRR_DRV:-$(b "git+file://$REPO?rev=$TRR_REV#nix-ninja")}
TRR_TASK=${NN_TRR_TASK:-$(b "git+file://$REPO?rev=$TRR_REV#nix-ninja-task")}
# ARM 41's control is the parent of 35bd0c8, the commit that carries qtwebengine's
# gn ExternalProject configure inputs, composed source tree, and install dir.
QGN_REV=$(git -C "$REPO" rev-parse "${NN_QGN_REV:-35bd0c8^}") || exit 2
QGN_DRV=${NN_QGN_DRV:-$(b "git+file://$REPO?rev=$QGN_REV#nix-ninja")}
QGN_TASK=${NN_QGN_TASK:-$(b "git+file://$REPO?rev=$QGN_REV#nix-ninja-task")}
# ARMS 42-46 share a control: the parent of 37e658c, the earliest of their
# five readers (tablegen, xinclude, rst, gresource, python -m), so none is
# present. Arms 47, 49 and 50 use the pin pair, which predates theirs.
# licenses.py has no arm here: `licenses_resolve` refuses any script whose
# sha256 is not the measured one, so a fixture cannot drive it.
EAR_REV=$(git -C "$REPO" rev-parse "${NN_EAR_REV:-37e658c^}") || exit 2
EAR_DRV=${NN_EAR_DRV:-$(b "git+file://$REPO?rev=$EAR_REV#nix-ninja")}
EAR_TASK=${NN_EAR_TASK:-$(b "git+file://$REPO?rev=$EAR_REV#nix-ninja-task")}
# ARM 35's control is the parent of 749d4ce, the commit that reads a response
# file's quoted tokens and scans every @file of an edge; there neither the
# quoted object nor the second file's archive is carried.
RSPQ_REV=$(git -C "$REPO" rev-parse "${NN_RSPQ_REV:-749d4ce^}") || exit 2
RSPQ_DRV=${NN_RSPQ_DRV:-$(b "git+file://$REPO?rev=$RSPQ_REV#nix-ninja")}
RSPQ_TASK=${NN_RSPQ_TASK:-$(b "git+file://$REPO?rev=$RSPQ_REV#nix-ninja-task")}
# Its second control is c627aa8, the parent of the commit that rebases a
# response-file token at its leading ancestor only and uploads an undeclared
# later @file; there the quoted object rides but neither the ABS_PATH object
# nor lflags.rsp does.
RSPA_REV=$(git -C "$REPO" rev-parse "${NN_RSPA_REV:-c627aa8}") || exit 2
RSPA_DRV=${NN_RSPA_DRV:-$(b "git+file://$REPO?rev=$RSPA_REV#nix-ninja")}
RSPA_TASK=${NN_RSPA_TASK:-$(b "git+file://$REPO?rev=$RSPA_REV#nix-ninja-task")}
# ARMS 52 TO 56 share one control, bc73280, the parent of the first commit
# that spells a reader's candidate relative to the `cd` target. There a `cd`
# INTO the build dir drops every such input, and a store hit spelled as a
# climb is still carried.
CWD_REV=$(git -C "$REPO" rev-parse "${NN_CWD_REV:-bc73280}") || exit 2
CWD_DRV=${NN_CWD_DRV:-$(b "git+file://$REPO?rev=$CWD_REV#nix-ninja")}
CWD_TASK=${NN_CWD_TASK:-$(b "git+file://$REPO?rev=$CWD_REV#nix-ninja-task")}
# ARMS 82 TO 86 share one control, 93b298c, which precedes the series6
# branch's first fix commit (f20c18a, the pycparser preprocessor), so NONE of
# their fixes is present there: the pycparser reader, NetworkManager's
# property-info headers, the two undeclared-write readers (gen_dynamic_list,
# update_build_version) and the quoted-assignment step-over are all absent.
# One pair for all five, pinned by revision like the controls above.
SR6_REV=$(git -C "$REPO" rev-parse "${NN_SR6_REV:-93b298c}") || exit 2
SR6_DRV=${NN_SR6_DRV:-$(b "git+file://$REPO?rev=$SR6_REV#nix-ninja")}
SR6_TASK=${NN_SR6_TASK:-$(b "git+file://$REPO?rev=$SR6_REV#nix-ninja-task")}
px() { [ -s "${NN_PX:-}/$1" ] && { echo "$(<"$NN_PX/$1")"; return; }; b --impure --expr "let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; p = f.inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}; in p.$1" | tail -1; }

SRC=${NN_GATE_SRC:-$REPO}
NN=$(b "$SRC#nix-ninja") || { echo "NO ANSWER: the driver did not build"; exit 2; }
TASK=$(b "$SRC#nix-ninja-task") || { echo "NO ANSWER: the task binary did not build"; exit 2; }
CU=$(px coreutils); BASH=$(px bash); PE=$(px patchelf); CC=$(px gcc)
GR=$(px gnugrep); MESON=$(px meson); SWIG=$(px swig); PB=$(px protobuf)
# glib-mkenums is a python script in glib's -dev output, so the PATH entry
# is that output's bin, resolved from the package the fixture actually runs.
# glib-mkenums lives in the -dev output, NOT the -bin one `px glib` returns
# (that output holds the shared library).
MKENUMS_BIN=$(px glib.dev)/bin/glib-mkenums
[ -x "$MKENUMS_BIN" ] || { echo "NO ANSWER: glib's dev output holds no glib-mkenums, so arm 6 cannot run"; exit 2; }
CM=$(px cmake); CMAKE_BIN="$CM/bin/cmake"; CMAKE_BIN_DIR="$CM/bin"
# The flake's own nix input, never whichever nix the store lists first: that
# was 2.35.2 beside a 2.37 input. `nix flake check` builds the same path.
NIXP=$(b --impure --expr "(builtins.getFlake \"git+file://$REPO?shallow=1\").inputs.nix.packages.\${builtins.currentSystem}.default" | tail -1)
for t in "$CU" "$BASH" "$PE" "$CC" "$MESON" "$SWIG" "$PB" "$NIXP"; do
  [ -n "$t" ] || { echo "NO ANSWER: a tool did not resolve"; exit 2; }
done

D=$(mktemp -d -t nn-readerwiring-XXXXXX)
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$D"' EXIT

# drive <driver> <taskbin> <build dir> <target> > json
drive() {
  ( cd "$3" || exit 2
    PATH="${DRIVE_EXTRA_PATH:+$DRIVE_EXTRA_PATH:}$1/bin:$2/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$MESON/bin:$SWIG/bin:$PB/bin" \
    NIX_NINJA_TASK="$2/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT="${DRIVE_IMPLICIT_LIMIT:-0}" \
    "$1/bin/nix-ninja" -t drv "$4" 2>"$3/drive.err"
  )
}

# carries <json> <substring>
carries() { command grep -c "$2" "$1" 2>/dev/null || true; }

# carries_inputs <json> <substring>: matches inside NIX_NINJA_INPUTS only.
# `carries` greps the whole derivation including `args`, so a subject the
# command itself names (a copy source IS argv) reads carried on both sides
# and the pin control can never fail. Scoped counting is the fix the arm-23
# pin failure paid for.
carries_inputs() { python3 -c "
import json,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
print(sum(v.get('env',{}).get('NIX_NINJA_INPUTS','').count('$2') for v in d.values()))"; }

# carries_outputs <json> <substring>: matches inside NIX_NINJA_OUTPUTS only,
# for the same reason: the doxygen edge's own command names its html tree
# (`cmake -E make_directory`), so a whole-derivation grep reads it carried
# before any reader runs.
# input_entry <json> <build-relative path>: how many NIX_NINJA_INPUTS entries
# name exactly that path (normalized), where a substring count cannot tell a
# directory from everything under it.
input_entry() { python3 -c "
import json,os,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
print(sum(os.path.normpath(l.split(':')[1])==os.path.normpath('$2') for v in d.values() for l in v.get('env',{}).get('NIX_NINJA_INPUTS','').split(chr(10)) if l.count(':')>=2))"; }

carries_outputs() { python3 -c "
import json,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
print(sum(v.get('env',{}).get('NIX_NINJA_OUTPUTS','').count('$2') for v in d.values()))"; }

# env_is_one <json> <KEY>: how many derivations set KEY to 1.
env_is_one() { python3 -c "
import json,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
print(sum(v.get('env',{}).get('$2')=='1' for v in d.values()))"; }

# carries_aliases <json> <substring>: matches inside NIX_NINJA_ALIASES only,
# where an alias rides as link text (`link=target`).
carries_aliases() { python3 -c "
import json,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
print(sum(v.get('env',{}).get('NIX_NINJA_ALIASES','').count('$2') for v in d.values()))"; }

# ---- ARM 1: libnvme's swig `%include`, resolved by swig against the CWD ----
S1=$D/swig; mkdir -p "$S1/build" "$S1/libnvme" "$S1/src/nvme"
printf 'int types_seed(void);\n' > "$S1/src/nvme/types.h"
printf '%%module nvme\n%%include "../src/nvme/types.h"\n' > "$S1/libnvme/nvme.i"
# The edge declares ONLY the .i. types.h exists on disk and is declared by no
# edge, which is the class: swig resolves the %include itself.
printf 'rule swig\n  command = swig -o $out $in\nbuild nvme_wrap.c: swig ../libnvme/nvme.i\n' \
  > "$S1/build/build.ninja"
drive "$NN" "$TASK" "$S1/build" nvme_wrap.c > "$D/swig.json" 2>"$D/swig.rc.err" || {
  echo "NO ANSWER: the swig drive did not emit a derivation"; tail -3 "$S1/build/drive.err"; exit 2; }
S_HERE=$(carries "$D/swig.json" 'types\.h')
S_DECL=$(carries "$D/swig.json" 'nvme\.i')

# ---- ARM 26: qtwebengine's flatc `include`, resolved through -I ------------
# MEASURED 2026-10-20 on qtwebengine 6.11.2 (task
# `nclyj94lf5afqs4byc9cszbdhvvnqm99-ninja-build.drv`): the flatc edge declares
# only `indexed_ruleset.fbs`, which includes
# `components/url_pattern_index/flat/url_pattern_index.fbs` through the
# command's `-I` root, and the run died `unable to load include file`. Same
# family as the swig `%include` and protoc `import` readers. The tool is a
# stub that exits 0: the drive only parses argv, and production runs flatc
# behind `gn_run_binary.py host/flatc`, which the trigger matches by
# basename. The `-I` uses the separated spelling production emits.
S26=$D/flatc; mkdir -p "$S26/build/gen" "$S26/build/tools" "$S26/chromium/x" "$S26/chromium/common"
printf '#!/bin/sh\nexit 0\n' > "$S26/build/tools/flatc"; chmod +x "$S26/build/tools/flatc"
printf 'include "common/inc.fbs";\ntable T { a: int; }\nroot_type T;\n' > "$S26/chromium/x/top.fbs"
printf 'include "nested.fbs";\ntable I { b: int; }\n' > "$S26/chromium/common/inc.fbs"
printf 'table N { c: int; }\n' > "$S26/chromium/common/nested.fbs"
# THE -I ROOT MUST BE OVER DIR_UPLOAD_CAP AND HOLD A PYTHON PACKAGE, as
# chromium's is. The dir-arg route carries a small root whole, so a
# three-file root reads carried at the pin and the control cannot fail
# (measured: pin inc=1 on the first version of this arm). Over the cap with
# a package, that route uploads only the package, which is what production
# printed: `dir arg .../src/3rdparty/chromium exceeds 1024 files; uploaded
# only its python packages (327 files)`.
mkdir -p "$S26/chromium/pkg" "$S26/chromium/filler"
: > "$S26/chromium/pkg/__init__.py"
( cd "$S26/chromium/filler" && seq 1 1100 | xargs touch )
cat > "$S26/build/build.ninja" <<EOF
rule flatc
  command = $S26/build/tools/flatc -c --keep-prefix -o gen -I ../chromium ../chromium/x/top.fbs
build gen/top_generated.h: flatc ../chromium/x/top.fbs
EOF
drive "$NN" "$TASK" "$S26/build" gen/top_generated.h > "$D/flatc.json" 2>"$D/flatc.rc.err" || {
  echo "NO ANSWER: the flatc drive did not emit a derivation"; tail -3 "$S26/build/drive.err"; exit 2; }
F_HERE=$(carries_inputs "$D/flatc.json" 'common/inc.fbs')
F_DECL=$(carries_inputs "$D/flatc.json" 'chromium/x/top.fbs')
# THE SECOND LEVEL, carried only by a closure: flatc parses an included
# schema as a source of its own, so `nested.fbs` is opened as surely as
# `inc.fbs`. The pin has no flatc reader at all, so its 0 isolates the
# closure rather than the reader.
F_NESTED=$(carries_inputs "$D/flatc.json" 'common/nested.fbs')

# ---- ARM 80: Lix's capnp `import`, absolute paths resolved through -I ------
# Lix's capnp edge declares only `hook-instance.capnp`, which imports
# `/lix/libutil/logging.capnp`, which imports `/lix/libutil/types.capnp`,
# both through `-I..`; the run died `Import failed:
# /lix/libutil/types.capnp` on each edge whose schema imports. The argv is
# production's (`capnpc_wrapper` in the build dir); the tool is a stub, since
# the drive only parses argv. A path starting `/` resolves in the roots and never
# beside the importer, so a copy planted there is a decoy. The root is over
# DIR_UPLOAD_CAP with a python package, as arm 26's, so the dir-arg route
# cannot carry it whole and read as the reader.
S80=$D/capnp; mkdir -p "$S80/build" "$S80/lix/libstore/build/lix/libutil" "$S80/lix/libutil" \
  "$S80/pkg" "$S80/filler"
printf '#!/bin/sh\nexit 0\n' > "$S80/build/capnpc_wrapper"; chmod +x "$S80/build/capnpc_wrapper"
printf '@0xf1;\nusing Log = import "/lix/libutil/logging.capnp";\nusing Cxx = import "/capnp/c++.capnp";\n' \
  > "$S80/lix/libstore/build/hook-instance.capnp"
printf '@0xf2;\nusing Types = import "/lix/libutil/types.capnp";\n' > "$S80/lix/libutil/logging.capnp"
printf '@0xf3;\n' > "$S80/lix/libutil/types.capnp"
printf '@0xf4;\n' > "$S80/lix/libstore/build/lix/libutil/logging.capnp"
: > "$S80/pkg/__init__.py"
( cd "$S80/filler" && seq 1 1100 | xargs touch )
cat > "$S80/build/build.ninja" <<EOF
rule capnp
  command = $S80/build/capnpc_wrapper --language=c++ --src-prefix=../lix/libstore/build --outdir=lix/libstore/build --depfile=lix/libstore/build/hook-instance.capnp.d -I.. ../lix/libstore/build/hook-instance.capnp
build lix/libstore/build/hook-instance.capnp.h: capnp ../lix/libstore/build/hook-instance.capnp
EOF
# The plugin capnp execs by bare name (capnpc-c++) resolves on the DRIVER's
# PATH, so this arm alone drives with capnproto on it; the emitted PATH must
# then carry capnproto's bin. Added for this arm only: on every drive it would
# change what other fixtures' bare names resolve to.
CAPNP=$(px capnproto)
[ -x "$CAPNP/bin/capnpc-c++" ] || { echo "NO ANSWER: capnproto did not resolve (got '$CAPNP')"; exit 2; }
DRIVE_EXTRA_PATH="$CAPNP/bin" drive "$NN" "$TASK" "$S80/build" lix/libstore/build/hook-instance.capnp.h > "$D/capnp.json" 2>"$D/capnp.rc.err" || {
  echo "NO ANSWER: the capnp drive did not emit a derivation"; tail -3 "$S80/build/drive.err"; exit 2; }
# Exact build paths: a store name carries the basename, so a substring
# count would read the decoy as the import.
CP_DECL=$(input_entry "$D/capnp.json" '../lix/libstore/build/hook-instance.capnp')
CP_HERE=$(input_entry "$D/capnp.json" '../lix/libutil/logging.capnp')
CP_NESTED=$(input_entry "$D/capnp.json" '../lix/libutil/types.capnp')
CP_DECOY=$(input_entry "$D/capnp.json" '../lix/libstore/build/lix/libutil/logging.capnp')

# ---- ARM 81: the header behind a clang precompiled header ------------------
# Lix's `lix/nix/nix.p/*.cc.o` tasks died `could not find file
# '/build/source/lix/pch/precompiled-headers.hh' referenced by AST file`:
# clang checks an `-include-pch x.pch` compile against the header recorded
# inside the .pch, and the compile edge declares only the .pch. Meson attaches
# it as an IMPLICIT input (`element.add_dep(pch_dep)`, ninjabackend.py of
# meson 1.10.2), as here; the flags are production's, and the .pch edge is
# meson's `generate_pch_rule_for` shape, a `deps = gcc` compile with `-c`
# (the drive REALISES the .pch, so an edge that cannot discover the header's
# own include fails before the subject is read). The compiler is g++
# because the drive's PATH carries gcc only, and the rule keys on the
# `-include-pch` token alone. The header's own include must follow (it is a
# scan seed once declared), and the same edge WITHOUT the flag is the control.
S81=$D/pch; mkdir -p "$S81/build/lix/nix/nix.p" "$S81/lix/pch" "$S81/lix/nix"
printf '#include "deep.hh"\n' > "$S81/lix/pch/precompiled-headers.hh"
printf 'int deep;\n' > "$S81/lix/pch/deep.hh"
printf 'int main(void){return 0;}\n' > "$S81/lix/nix/main.cc"
cat > "$S81/build/build.ninja" <<EOF
rule cpp_PCH
  command = g++ -x c++-header -std=c++23 -MD -MQ \$out -MF \$out.d -o \$out -c \$in
  deps = gcc
  depfile = \$out.d
rule cpp_COMPILER
  command = g++ -Ilix/nix/nix.p -Ilix/nix -I../lix/nix -I. -I.. -fpch-instantiate-templates -include-pch lix/nix/nix.p/precompiled-headers.hh.pch -std=c++23 -MD -MQ \$out -MF \$out.d -o \$out -c \$in
  deps = gcc
  depfile = \$out.d
rule cpp_NOPCH
  command = g++ -Ilix/nix/nix.p -Ilix/nix -I../lix/nix -I. -I.. -std=c++23 -MD -MQ \$out -MF \$out.d -o \$out -c \$in
  deps = gcc
  depfile = \$out.d
build lix/nix/nix.p/precompiled-headers.hh.pch: cpp_PCH ../lix/pch/precompiled-headers.hh
build lix/nix/nix.p/main.cc.o: cpp_COMPILER ../lix/nix/main.cc | lix/nix/nix.p/precompiled-headers.hh.pch
build lix/nix/nix.p/plain.cc.o: cpp_NOPCH ../lix/nix/main.cc | lix/nix/nix.p/precompiled-headers.hh.pch
EOF
drive "$NN" "$TASK" "$S81/build" lix/nix/nix.p/main.cc.o > "$D/pch.json" || {
  echo "NO ANSWER: the -include-pch drive did not emit a derivation"; tail -3 "$S81/build/drive.err"; exit 2; }
drive "$NN" "$TASK" "$S81/build" lix/nix/nix.p/plain.cc.o > "$D/pch.ctl.json" || {
  echo "NO ANSWER: the plain compile drive did not emit a derivation"; tail -3 "$S81/build/drive.err"; exit 2; }
PCH_DECL=$(input_entry "$D/pch.json" '../lix/nix/main.cc')
PCH_HDR=$(input_entry "$D/pch.json" '../lix/pch/precompiled-headers.hh')
PCH_DEEP=$(input_entry "$D/pch.json" '../lix/pch/deep.hh')
PCH_CTL=$(input_entry "$D/pch.ctl.json" '../lix/pch/precompiled-headers.hh')

# ---- ARM 36: gtk's sassc `@import`, resolved beside each importer ----------
# MEASURED on gtk 3.24.52 on configuration B (task `lri4k6m1...-ninja-build.drv`):
# the theme edge declares only `gtk-contained.scss`, which imports the sibling
# partial `_colors-hc.scss` and `../Adwaita/_drawing.scss`, and the run died
# `File to import not found or unreadable: colors-hc`. The argv is the
# production one; the tool is a stub, since the drive only parses argv. The
# nested import (`colors` from Adwaita) must resolve beside ITS importer:
# HighContrast's `_colors.scss` is a decoy that must not be carried.
S36=$D/sassc; mkdir -p "$S36/build/tools" "$S36/build/gtk/theme/HighContrast" \
  "$S36/gtk/theme/HighContrast" "$S36/gtk/theme/Adwaita"
printf '#!/bin/sh\nexit 0\n' > "$S36/build/tools/sassc"; chmod +x "$S36/build/tools/sassc"
printf "@import 'colors-hc';\n@import '../Adwaita/drawing';\n" > "$S36/gtk/theme/HighContrast/gtk-contained.scss"
printf '$hc: 1;\n' > "$S36/gtk/theme/HighContrast/_colors-hc.scss"
printf '$decoy: 1;\n' > "$S36/gtk/theme/HighContrast/_colors.scss"
printf "@import 'colors';\n" > "$S36/gtk/theme/Adwaita/_drawing.scss"
printf '$ad: 1;\n' > "$S36/gtk/theme/Adwaita/_colors.scss"
cat > "$S36/build/build.ninja" <<EOF
rule sassc
  command = $S36/build/tools/sassc -a -M -t compact \$in \$out
build gtk/theme/HighContrast/gtk-contained.css: sassc ../gtk/theme/HighContrast/gtk-contained.scss
EOF
drive "$NN" "$TASK" "$S36/build" gtk/theme/HighContrast/gtk-contained.css > "$D/sassc.json" 2>"$D/sassc.rc.err" || {
  echo "NO ANSWER: the sassc drive did not emit a derivation"; tail -3 "$S36/build/drive.err"; exit 2; }
SC_HC=$(carries_inputs "$D/sassc.json" 'HighContrast/_colors-hc.scss')
SC_DRAW=$(carries_inputs "$D/sassc.json" 'Adwaita/_drawing.scss')
SC_NESTED=$(carries_inputs "$D/sassc.json" 'Adwaita/_colors.scss')
SC_DECOY=$(carries_inputs "$D/sassc.json" 'HighContrast/_colors.scss')
SC_DECL=$(carries_inputs "$D/sassc.json" 'HighContrast/gtk-contained.scss')

# ---- ARM 37: xkeyboard-config's map-variants.py reads symbols/ by its location
# MEASURED on xkeyboard-config 2.47 on configuration B (task
# `073nz40z...-ninja-build.drv`): meson runs `rules/compat/map-variants.py` as
# a program, the script takes its root three levels above itself and asserts
# `symbols/` is a directory, and the task died `AssertionError` with no
# symbols/ input. The argv is the production one; the drive only parses it.
# `keycodes/` is a decoy: this script never reads it, so it must not ride.
S37=$D/xkbmv; mkdir -p "$S37/build/rules" "$S37/rules/compat" "$S37/symbols/macintosh_vndr" "$S37/keycodes"
printf '#!/bin/sh\nexit 0\n' > "$S37/rules/compat/map-variants.py"; chmod +x "$S37/rules/compat/map-variants.py"
printf '\n' > "$S37/rules/compat/variantsMapping-vendors.lst"
printf 'xkb_symbols "backspace" {};\n' > "$S37/symbols/capslock"
ln -s capslock "$S37/symbols/caps"
printf 'xkb_symbols "x" {};\n' > "$S37/symbols/macintosh_vndr/apple"
printf 'xkb_keycodes "evdev" {};\n' > "$S37/keycodes/evdev"
cat > "$S37/build/build.ninja" <<EOF
rule mv
  command = $S37/rules/compat/map-variants.py --has-variant --number=1 --vendor \$out ../rules/compat/variantsMapping-vendors.lst
build rules/0141-ml1v1_s.part: mv ../rules/compat/variantsMapping-vendors.lst
EOF
drive "$NN" "$TASK" "$S37/build" rules/0141-ml1v1_s.part > "$D/xkbmv.json" 2>"$D/xkbmv.rc.err" || {
  echo "NO ANSWER: the map-variants drive did not emit a derivation"; tail -3 "$S37/build/drive.err"; exit 2; }
MV_DECL=$(carries_inputs "$D/xkbmv.json" 'variantsMapping-vendors.lst')
MV_FILE=$(carries_inputs "$D/xkbmv.json" 'symbols/capslock')
MV_VNDR=$(carries_inputs "$D/xkbmv.json" 'symbols/macintosh_vndr/apple')
MV_DECOY=$(carries_inputs "$D/xkbmv.json" 'keycodes/evdev')
MV_COPY=$(env_is_one "$D/xkbmv.json" NIX_NINJA_COPY_INPUTS)

# ---- ARM 2: colord's msgfmt ITS lookup through --datadirs --------------
S2=$D/its; mkdir -p "$S2/build" "$S2/data/profiles/its"
printf '<locatingRules>\n  <locatingRule pattern="*.iccprofile.xml">\n    <documentRule localName="profile" target="colord.its"/>\n  </locatingRule>\n</locatingRules>\n' \
  > "$S2/data/profiles/its/colord.loc"
printf '<its/>\n' > "$S2/data/profiles/its/colord.its"
# The REAL command form meson emits, and the .its name appears in NO meson file:
# only the locating rule names it.
printf 'rule fmt\n  command = meson --internal msgfmthelper --datadirs=../data/profiles in out x\nbuild out.xml: fmt ../data/profiles/its/colord.loc\n' \
  > "$S2/build/build.ninja"
drive "$NN" "$TASK" "$S2/build" out.xml > "$D/its.json" 2>"$D/its.rc.err" || {
  echo "NO ANSWER: the ITS drive did not emit a derivation"; tail -3 "$S2/build/drive.err"; exit 2; }
I_HERE=$(carries "$D/its.json" 'colord\.its')

# ---- ARM 3: upb's protoc `import` closure, resolved through -I ----------
# The edge declares ONLY the argv proto; its imports are siblings the command
# resolves through `-I .`, exactly upb's failing edges (134 tasks, two desktop
# rounds at pin 348e2cf). Without the reader the derivation carries the argv
# proto and neither import.
#
# ONE ARM PER IMPORT QUALIFIER, and the qualifier is the arm that matters:
# protobuf 36.2's own tree carries `import "` 247, `import option "` 33 and
# `import public "` 27. The first version of this arm used only the plain and
# `public` forms, so it passed while `import option` - the `edition = "2024"`
# spelling that failed 162 tasks on KDE at pin 16a3e01 - was dropped in
# silence. A fixture that exercises two of three spellings cannot see the
# third, which is the fixture-shape lesson this corpus keeps paying for.
S3=$D/proto; mkdir -p "$S3/build/upb/util" "$S3/build/upb/test"
printf 'syntax = "proto2";\nimport public "upb/util/def_to_proto_public_import_test.proto";\nimport "upb/util/def_to_proto_regular_import_test.proto";\nimport option "upb/test/custom_options.proto";\n' \
  > "$S3/build/upb/util/def_to_proto_test.proto"
printf 'syntax = "proto2";\n' > "$S3/build/upb/util/def_to_proto_public_import_test.proto"
printf 'syntax = "proto2";\n' > "$S3/build/upb/util/def_to_proto_regular_import_test.proto"
printf 'syntax = "proto2";\n' > "$S3/build/upb/test/custom_options.proto"
# The real command shape from the failing derivation (its `cd` is ABSOLUTE
# and so lands on the build dir itself; a relative `cd build` here would
# re-root the reader one level too deep, the known rebase trap), plugin
# flag, one -I root, one positional proto.
printf 'rule protoc\n  command = protoc --upbdefs_out :. --plugin=protoc-gen-upbdefs=protoc-gen-upbdefs -I . upb/util/def_to_proto_test.proto\nbuild upb/util/def_to_proto_test.upbdefs.h: protoc upb/util/def_to_proto_test.proto\n' \
  > "$S3/build/build.ninja"
drive "$NN" "$TASK" "$S3/build" upb/util/def_to_proto_test.upbdefs.h > "$D/proto.json" 2>"$D/proto.rc.err" || {
  echo "NO ANSWER: the protoc drive did not emit a derivation"; tail -3 "$S3/build/drive.err"; exit 2; }
P_PUB=$(carries "$D/proto.json" 'def_to_proto_public_import_test\.proto')
P_REG=$(carries "$D/proto.json" 'def_to_proto_regular_import_test\.proto')
P_OPT=$(carries "$D/proto.json" 'upb/test/custom_options\.proto')

# ---- ARM 4: an ExternalProject step's ninja on PATH, and its BINARY_DIR ----
# The two ExternalProject arms (34038d2, with the gates at e93c9da and 425778a),
# at -t drv level so the corpus can guard them in seconds.
# The B witness (external-project-configure-b.sh) is the number for the package,
# but it is minutes and excluded; a regression to either arm would otherwise go
# unguarded between drives. Both arms are pure cmdline/input-set logic, which is
# exactly what -t drv exercises.
#
# NINJA MUST BE AN INPUT for the PATH arm to fire (ninja_input asks the step's
# OWN inputs), and it arrives the way it does in the real drv - through
# XDG_DATA_DIRS naming ninja's share/. CMake is on PATH here so cmdline_binary
# resolves and the step is not refused first.
S4=$D/ep; mkdir -p "$S4/build/deps/src/dep"
printf 'cmake_minimum_required(VERSION 3.20)\n' > "$S4/build/deps/src/dep/CMakeLists.txt"
# The real nghttp2 configure shape: leading cd into the binary dir it writes,
# -GNinja, the separated -S and -B, and the stamp touch.
printf 'rule cfg\n  command = cd . && %s -GNinja -S deps/src/dep -B deps/build/dep && %s -E touch dep-prefix/src/dep-stamp/dep-configure\nbuild dep-prefix/src/dep-stamp/dep-configure: cfg\n' "$CMAKE_BIN" "$CMAKE_BIN" \
  > "$S4/build/build.ninja"
mkdir -p "$S4/build/dep-prefix/src/dep-stamp"
# Drive with ninja's share on XDG_DATA_DIRS, which is how the real drv carries it.
NINJA_STORE=$(px ninja)
if [ -z "$NINJA_STORE" ]; then
  echo "NO ANSWER: nixpkgs' ninja did not resolve, so the PATH arm cannot be exercised"; exit 2
fi
( cd "$S4/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$CMAKE_BIN_DIR" \
  XDG_DATA_DIRS="$NINJA_STORE/share" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv dep-prefix/src/dep-stamp/dep-configure > "$D/ep.json" 2>"$S4/build/drive.err"
) || { echo "NO ANSWER: the ExternalProject drive did not emit a derivation"; tail -3 "$S4/build/drive.err"; exit 2; }
E_NINJA=$(python3 -c "
import json,sys
try: d=json.load(open('$D/ep.json'))
except Exception: print(0); sys.exit()
print(int(any('ninja-1.13' in p for v in d.values() for p in v['env'].get('PATH','').split(':'))))")
E_BINDIR=$(python3 -c "
import json,sys
try: d=json.load(open('$D/ep.json'))
except Exception: print(0); sys.exit()
print(int(any(l.split(':')[1]=='deps/build/dep' for v in d.values() for l in v['env'].get('NIX_NINJA_OUTPUTS','').split(chr(10)) if l)))")

# ---- ARM 5: a reader reached by EVERY task must be gated on its subject ----
# THE CLASS THAT SHIPPED BROKEN TWICE. `external_project_binary_dir` is called
# from `undeclared_outputs`, which every task with a cmdline reaches, and its
# first two versions matched on the FLAG PAIR (`-S` with `-B`) instead of on the
# step - so it fired on CMake's REGENERATE edge, which CMake writes into every
# CMake+Ninja build.ninja:
#     cmake --regenerate-during-build -S<src> -B<build>
# and declared the binary dir as an undeclared OUTPUT TREE of a task that is not
# an ExternalProject step. Reproduced 2026-10-12 against e93c9da: the fixture
# below emitted ['build.ninja', 'sub'] where HEAD emits ['build.ninja'].
#
# WHAT THIS ARM ASSERTS: an edge whose output is NOT step-shaped, carrying the
# real regenerate pair, declares NO tree. A regression to an ungated reader puts
# `sub` back in NIX_NINJA_OUTPUTS and this FAILS. `-B` points UNDER the build
# dir deliberately: a destination outside it is dropped by relative_from, which
# is why a fixture with an absolute -B elsewhere cannot see this class.
# The edge's output is `regen.out`, not `build.ninja`: since dc5a0fa a request
# for the manifest the run loaded is answered without deriving anything, so a
# drive of `build.ninja` emits nothing. The reader is gated on step-shaped
# outputs, which neither name is.
S5=$D/regen; mkdir -p "$S5/build/CMakeFiles"
printf 'stamp\n' > "$S5/build/CMakeFiles/foo.stamp"
printf 'rule RERUN_CMAKE\n  command = cd . && %s --regenerate-during-build -S%s/build -B%s/build/sub\n  pool = console\nbuild regen.out: RERUN_CMAKE | CMakeFiles/foo.stamp\n' "$CMAKE_BIN" "$S5" "$S5" \
  > "$S5/build/build.ninja"
( cd "$S5/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$CMAKE_BIN_DIR" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv regen.out > "$D/regen.json" 2>"$S5/build/drive.err"
) || { echo "NO ANSWER: the REGENERATE drive did not emit a derivation"; tail -3 "$S5/build/drive.err"; exit 2; }
E_REGEN=$(python3 -c "
import json,sys
try: d=json.load(open('$D/regen.json'))
except Exception: print(-1); sys.exit()
outs=[l.split(':')[1] for v in d.values() for l in v['env'].get('NIX_NINJA_OUTPUTS','').split(chr(10)) if l]
print(int('sub' in outs))")

# ---- ARM 6: a `cd` ABOVE the build dir, which the rewrite DROPS ----------
# THE ARM THAT WOULD HAVE CAUGHT THE FIRST VERSION OF THE glib-mkenums READER,
# and the reason it exists: that version resolved the command's names against
# the BUILD DIR, because `rewrite_cmdline` DELETES a `cd` prologue whose target
# is above the build dir (its "A CD TARGET ABOVE THE BUILD DIR" arm) - so the
# `cd` the reader saw had already been removed and its cwd fell back to the
# build dir. The reader looked in the wrong directory and carried nothing, which
# the unit test could not see because it called the resolver DIRECTLY with the
# cwd it had chosen. Measured 2026-10-14: the drive on ayatana-ido's own
# build.ninja emitted 15 inputs and no template, while the file sat at `../src`.
#
# THE GEOMETRY IS THE POINT: the template and the headers live in a directory
# that is a SIBLING of the build dir, reached by the command's own `cd`, and the
# edge declares none of them. A fixture that put them UNDER the build dir would
# pass against the broken reader and model nothing.
S6=$D/mkenums; mkdir -p "$S6/src" "$S6/build"
printf 'TEMPLATE
' > "$S6/src/gen.h.template"
printf '#define A 1\n' > "$S6/src/a.h"
printf 'rule mkenums\n  command = cd %s/src && %s --template gen.h.template a.h --output=%s/build/gen.h\nbuild gen.h: mkenums\n' \
  "$S6" "$MKENUMS_BIN" "$S6" > "$S6/build/build.ninja"
printf 'int main(void){return 0;}\n' > /dev/null
( cd "$S6/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv gen.h > "$D/mkenums.json" 2>"$S6/build/drive.err"
) || { echo "NO ANSWER: the glib-mkenums drive did not emit a derivation"; tail -3 "$S6/build/drive.err"; exit 2; }
M_TMPL=$(carries "$D/mkenums.json" 'gen\.h\.template')
M_HDR=$(carries "$D/mkenums.json" 'src/a\.h')

# ---- ARM 7: a scanner that shells out to the compiler UNNAMED -----------
# THE THIRD SHAPE of "execs the compiler without naming it", and the two
# existing arms are both silent on it: the NAME test sees no bare toolchain
# (the scanner is named by absolute store path), and the OUTPUT-shape arm
# exists for generators that write an object (`dtrace -G`), while this one
# writes a `.gir`.
#
# MEASURED 2026-10-16 on libayatana-appindicator 0.5.92, task
# `cnayivpcpxk9j6dgd7abvjndj7cvh5gf`: g-ir-scanner resolved its sources and
# ran, then died `FileNotFoundError: [Errno 2] 'gcc'` through
# `giscanner/ccompiler.py` -> distutils `UnixCCompiler` -> `spawn.py`, with
# ten PATH entries and no compiler among them.
#
# WHAT THIS SCORES IS THE EMITTED PATH, not the input list: the fix carries
# the compiler CLOSURE and pushes its `bin` onto the task's PATH, so a
# fixture that only counted inputs would read zero on both sides. The
# scanner here is a stub that prints its own PATH, because the arm is about
# what the DRIVER emits and a real scanner would need the whole
# introspection toolchain to run.
S7=$D/gircc; mkdir -p "$S7/src" "$S7/build"
printf 'int x;\n' > "$S7/src/app.c"
# The stub stands in for g-ir-scanner and must be reachable by the ABSOLUTE
# path the command spells, which is the property that made the name test
# silent. It writes the declared output so the drive has a shape to emit.
printf '#!/bin/sh\necho "$PATH" > "$(dirname "$0")/seen_path.txt"\n: > "$1"\n' > "$S7/g-ir-scanner"
chmod +x "$S7/g-ir-scanner"
printf 'rule gir\n  command = cd %s/src && %s/g-ir-scanner %s/build/out.gir app.c\nbuild out.gir: gir\n' \
  "$S7" "$S7" "$S7" > "$S7/build/build.ninja"
( cd "$S7/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv out.gir > "$D/gircc.json" 2>"$S7/build/drive.err"
) || { echo "NO ANSWER: the scanner-compiler drive did not emit a derivation"; tail -3 "$S7/build/drive.err"; exit 2; }
# The compiler must reach the task BOTH as an input and as a PATH entry, and
# THE TWO LIVE IN DIFFERENT FIELDS: `task.rs` inserts the compiler as an
# `Opaque` input, which lands in `inputs.srcs`, while `inputs.drvs` holds the
# DYNAMIC derivation inputs and is EMPTY here. Reading `drvs` alone returned 0
# against a derivation that carried the wrapper, which is the three-input-lists
# trap. Both fields are read, and the PATH entry is asserted
# too, because a fix that supplied one without the other would still fail.
G_CC=$(python3 -c "
import json
try: d=json.load(open('$D/gircc.json'))
except Exception: print(-1); sys.exit()
n=0
for v in d.values():
    ins=v.get('inputs',{})
    allins=' '.join(list(ins.get('srcs',[]))+list(ins.get('drvs',{}).keys()))
    onpath='gcc-wrapper' in v.get('env',{}).get('PATH','')
    if ('gcc-wrapper' in allins or 'gcc-16' in allins) and onpath: n+=1
print(n)")
# The same task must place its inputs as COPIES. g-ir-scanner records each
# source by `os.path.realpath`, relative to `--sources-top-dirs`; a source
# placed as a store link resolves out of the tree, and the `.gir` names its
# per-file store path (B-built graphene's Graphene-1.0.gir: 1518 store-path
# references, every `.c` source; the copied headers stay relative).
G_COPY=$(env_is_one "$D/gircc.json" NIX_NINJA_COPY_INPUTS)

# ---- ARM 8: the headers a scanned gir source INCLUDES -------------------
# g-ir-scanner preprocesses every header it is handed, so their includes are
# read too and no edge declares them. MEASURED 2026-10-16 on gnome-desktop
# 44.5's GnomeBG gir (task `p0iam8fhbzz7rbxa2x79195jga9hw3yv`): the filelist
# names `gnome-bg/gnome-bg.h`, which includes
# `<libgnome-desktop/gnome-desktop-thumbnail.h>` through `-I.../libgnome-desktop/..`,
# and the task died on it. The included header sits in a SIBLING directory of
# the listed one, reached only through the -I chain, and the build dir is a
# child of the source tree, which is the geometry that matters.
S8=$D/girinc; mkdir -p "$S8/src/lib/bg" "$S8/build"
printf '#include <lib/thumb.h>\n' > "$S8/src/lib/bg/bg.h"
printf '#define T 1\n' > "$S8/src/lib/thumb.h"
printf '%s/src/lib/bg/bg.h\n' "$S8" > "$S8/build/fl"
printf 'rule gir\n  command = %s/g-ir-scanner --filelist=%s/build/fl --output %s/build/out.gir -I%s/src/lib/.. --cflags-begin -I%s/src/lib/.. --cflags-end\nbuild out.gir: gir\n' \
  "$S7" "$S8" "$S8" "$S8" "$S8" > "$S8/build/build.ninja"
drive "$NN" "$TASK" "$S8/build" out.gir > "$D/girinc.json" \
  || { echo "NO ANSWER: the gir header-closure drive did not emit a derivation"; tail -3 "$S8/build/drive.err"; exit 2; }
H_THUMB=$(carries "$D/girinc.json" 'thumb\.h')
H_LISTED=$(carries "$D/girinc.json" 'bg\.h')

# ---- ARM 51: the sources a g-ir-scanner run names POSITIONALLY ----------
# Without `--filelist`, meson emits the sources as bare names after the
# program behind a `cd` into the source tree (libayatana-appindicator, argv
# read from `85mh8cgmszj3295m0q9vsh978ji03kbv-ninja-build.drv`:
# `cd /build/source/src && g-ir-scanner app-indicator.c app-indicator.h
# --add-include-path=... --output /build/source/build/src/...gir`). The
# scanner resolves each against the `cd` target and no edge declares them.
# No other arm asserted a positional source as an input: arm 7's edge names
# `app.c` positionally but scores only the compiler (as an input and on
# PATH), and arm 8 passes `--filelist`, so disabling this reader's dispatch
# left the gate green. The program is arm 7's stub; `-t drv` never runs it.
# Geometry as production: the `cd` target and the build dir are
# SIBLINGS. Counted in NIX_NINJA_INPUTS only: the names are argv, so a
# whole-derivation grep reads them carried on both sides.
S51=$D/girpos; mkdir -p "$S51/source/src" "$S51/source/build"
printf 'int posapp;\n' > "$S51/source/src/posapp.c"
printf 'extern int posapp;\n' > "$S51/source/src/posapp.h"
printf 'rule gir\n  command = cd %s/source/src && %s/g-ir-scanner posapp.c posapp.h --add-include-path=%s/source/build --output %s/source/build/Pos-0.1.gir\nbuild Pos-0.1.gir: gir\n' \
  "$S51" "$S7" "$S51" "$S51" > "$S51/source/build/build.ninja"
drive "$NN" "$TASK" "$S51/source/build" Pos-0.1.gir > "$D/girpos.json" \
  || { echo "NO ANSWER: the positional gir drive did not emit a derivation"; tail -3 "$S51/source/build/drive.err"; exit 2; }
GP_C=$(carries_inputs "$D/girpos.json" 'posapp.c')
GP_H=$(carries_inputs "$D/girpos.json" 'posapp.h')

# ---- ARM 52: bare-named inputs under a `cd` INTO the build dir ----------
# A `cd` into a build subdir (CMake's default custom-command working
# directory) survives the rewrite as `cd src`, and `referenced_file_rel`
# rebases every relative candidate under it. A candidate spelled relative to
# the build dir was rebased twice there and dropped with the file present,
# for the positional g-ir-scanner reader and glib-mkenums alike, and the gir
# header-closure seeds built from those candidates went with them. Arms 6
# and 51 `cd` ABOVE the build dir, which the rewrite drops, so they cannot
# see this. Exact NIX_NINJA_INPUTS entries: `mkin.h` is a substring of
# `mkin.h.template`, and the names are argv.
S52=$D/cwdin; mkdir -p "$S52/build/src"
printf 'int posin;\n' > "$S52/build/src/posin.c"
printf '#include "posinc.h"\n' > "$S52/build/src/posin.h"
printf '#define POSINC 1\n' > "$S52/build/src/posinc.h"
printf 'TEMPLATE\n' > "$S52/build/src/mkin.h.template"
printf '#define MKIN 1\n' > "$S52/build/src/mkin.h"
printf 'rule gir\n  command = cd %s/build/src && %s/g-ir-scanner posin.c posin.h --output %s/build/In-0.1.gir\nrule mkenums\n  command = cd %s/build/src && %s --template mkin.h.template mkin.h --output=%s/build/mkin-types.h\nbuild In-0.1.gir: gir\nbuild mkin-types.h: mkenums\n' \
  "$S52" "$S7" "$S52" "$S52" "$MKENUMS_BIN" "$S52" > "$S52/build/build.ninja"
cwdin_read() { # <driver> <task> <tag>: drive both edges, print the five counts
  drive "$1" "$2" "$S52/build" In-0.1.gir > "$D/cwdin-gir.$3.json" \
    || { echo "NO ANSWER: the in-build-cd gir drive ($3) did not emit a derivation"; tail -3 "$S52/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S52/build" mkin-types.h > "$D/cwdin-mk.$3.json" \
    || { echo "NO ANSWER: the in-build-cd glib-mkenums drive ($3) did not emit a derivation"; tail -3 "$S52/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/cwdin-gir.$3.json" src/posin.c) $(input_entry "$D/cwdin-gir.$3.json" src/posin.h) $(input_entry "$D/cwdin-gir.$3.json" src/posinc.h) $(input_entry "$D/cwdin-mk.$3.json" src/mkin.h.template) $(input_entry "$D/cwdin-mk.$3.json" src/mkin.h)"
}
CWDIN_HERE=$(cwdin_read "$NN" "$TASK" here) || { echo "$CWDIN_HERE"; exit 2; }
CWDIN_CTL=$(cwdin_read "$CWD_DRV" "$CWD_TASK" ctl) || { echo "$CWDIN_CTL"; exit 2; }

# ---- ARM 53: a protoc import under a `cd` INTO the build dir ------------
# The protoc import closure had arm 52's spelling defect: an imported proto
# spelled relative to the build dir, rebased under the surviving `cd` a
# second time and dropped. Arm 3 runs protoc from the build dir itself, so
# it cannot see this. The control is arm 52's (bc73280), which has the
# protoc reader and neither fix. valac's matching change needs a --vapidir
# the ancestor rewrite leaves absolute, which no fixture inside this gate's
# tree has; arm 56 places one in a sibling tree.
S53=$D/protoin; mkdir -p "$S53/build/src"
printf 'import "imp.proto";\n' > "$S53/build/src/top.proto"
printf 'syntax = "proto2";\n' > "$S53/build/src/imp.proto"
printf 'rule protoc\n  command = cd %s/build/src && protoc -I . --cpp_out=. top.proto\nbuild src/top.pb.h: protoc src/top.proto\n' \
  "$S53" > "$S53/build/build.ninja"
drive "$NN" "$TASK" "$S53/build" src/top.pb.h > "$D/protoin.json" \
  || { echo "NO ANSWER: the in-build-cd protoc drive did not emit a derivation"; tail -3 "$S53/build/drive.err"; exit 2; }
drive "$CWD_DRV" "$CWD_TASK" "$S53/build" src/top.pb.h > "$D/protoin.ctl.json" \
  || { echo "NO ANSWER: the in-build-cd protoc drive at the control did not emit a derivation"; tail -3 "$S53/build/drive.err"; exit 2; }
PI_HERE=$(input_entry "$D/protoin.json" src/imp.proto)
PI_CTL=$(input_entry "$D/protoin.ctl.json" src/imp.proto)
PI_TOP=$(input_entry "$D/protoin.json" src/top.proto)

# ---- ARM 54: a filelist entry and a node require under a `cd` INTO the build dir
# Two more readers with arm 52's spelling defect. g-ir-scanner's filelist:
# meson writes a custom target's output into it ABSOLUTE (`_make_gir_filelist`,
# meson 1.10.2), and an absolute entry in the build dir but outside the `cd`
# target came back build-relative. node.py's requires came back build-relative
# whole. Arm 8 runs its filelist edge from the build dir, so it cannot see
# this. `own.c`, listed relative and under the `cd` target, rides at the
# control too and is the floor. The control is arm 52's (bc73280).
S54=$D/listin; mkdir -p "$S54/build/src" "$S54/build/gen"
printf 'int gen;\n' > "$S54/build/gen/enums.c"
printf 'int own;\n' > "$S54/build/src/own.c"
printf '%s/build/gen/enums.c\nown.c\n' "$S54" > "$S54/build/src/files.txt"
printf "require('./lib');\n" > "$S54/build/src/main.js"
printf 'module.exports = 1;\n' > "$S54/build/src/lib.js"
printf 'rule gir\n  command = cd %s/build/src && %s/g-ir-scanner --filelist=files.txt --output %s/build/List-0.1.gir\nrule node\n  command = cd %s/build/src && %s/bin/echo node.py main.js > %s/build/node.out\nbuild List-0.1.gir: gir\nbuild node.out: node\n' \
  "$S54" "$S7" "$S54" "$S54" "$CU" "$S54" > "$S54/build/build.ninja"
listin_read() { # <driver> <task> <tag>: drive both edges, print enums.c own.c lib.js
  drive "$1" "$2" "$S54/build" List-0.1.gir > "$D/listin-gir.$3.json" \
    || { echo "NO ANSWER: the in-build-cd filelist drive ($3) did not emit a derivation"; tail -3 "$S54/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S54/build" node.out > "$D/listin-node.$3.json" \
    || { echo "NO ANSWER: the in-build-cd node drive ($3) did not emit a derivation"; tail -3 "$S54/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/listin-gir.$3.json" gen/enums.c) $(input_entry "$D/listin-gir.$3.json" src/own.c) $(input_entry "$D/listin-node.$3.json" src/lib.js)"
}
LISTIN_HERE=$(listin_read "$NN" "$TASK" here) || { echo "$LISTIN_HERE"; exit 2; }
LISTIN_CTL=$(listin_read "$CWD_DRV" "$CWD_TASK" ctl) || { echo "$LISTIN_CTL"; exit 2; }

# ---- ARM 55: a protoc import found in the STORE is not carried as a climb --
# The protoc reader spells each import relative to the directory the command
# runs in, so an import resolved through `-I <store>/include` came back as a
# climb out of the tree, and `referenced_file_rel` checked only an ABSOLUTE
# candidate against the store. The import is protobuf's own descriptor.proto
# through the gate's protobuf, as a project importing a well-known type
# through an explicit `-I` reaches it. The in-tree proto is the floor. The
# control is arm 52's (bc73280), which keeps the climb.
S55=$D/protostore; mkdir -p "$S55/build"
[ -f "$PB/include/google/protobuf/descriptor.proto" ] \
  || { echo "NO ANSWER: $PB/include has no google/protobuf/descriptor.proto, so arm 55 cannot run"; exit 2; }
printf 'import "google/protobuf/descriptor.proto";\nimport "own.proto";\n' > "$S55/build/top.proto"
printf 'syntax = "proto2";\n' > "$S55/build/own.proto"
printf 'rule protoc\n  command = protoc -I . -I %s/include --cpp_out=. top.proto\nbuild top.pb.h: protoc top.proto\n' \
  "$PB" > "$S55/build/build.ninja"
drive "$NN" "$TASK" "$S55/build" top.pb.h > "$D/protostore.json" \
  || { echo "NO ANSWER: the store-import protoc drive did not emit a derivation"; tail -3 "$S55/build/drive.err"; exit 2; }
drive "$CWD_DRV" "$CWD_TASK" "$S55/build" top.pb.h > "$D/protostore.ctl.json" \
  || { echo "NO ANSWER: the store-import protoc drive at the control did not emit a derivation"; tail -3 "$S55/build/drive.err"; exit 2; }
PS_HERE=$(carries_inputs "$D/protostore.json" 'descriptor.proto')
PS_CTL=$(carries_inputs "$D/protostore.ctl.json" 'descriptor.proto')
PS_OWN=$(input_entry "$D/protostore.json" own.proto)

# ---- ARM 9: an assembler's `%include`, resolved through its -I roots -----
# MEASURED 2026-10-16 on gst-plugins-good 1.28.7 (task
# `nid4161whsc19m3wdw8b27y88jrbqzg9`): `nasm -I../gst/deinterlace/x86/ ...
# ../gst/deinterlace/x86/yadif.asm` died `unable to open include file
# 'x86inc.asm'`; the edge declares the .asm alone. The geometry is the real
# one: sources ABOVE the build dir, the include reached through a -I root.
NASM=$(px nasm)
S9=$D/nasminc; mkdir -p "$S9/src/x86" "$S9/build"
printf '%%include "x86inc.asm"\n' > "$S9/src/x86/yadif.asm"
printf '; nothing\n' > "$S9/src/x86/x86inc.asm"
printf 'rule asm\n  command = %s/bin/nasm -I../src/x86/ -f elf64 -o yadif.o ../src/x86/yadif.asm\nbuild yadif.o: asm ../src/x86/yadif.asm\n' \
  "$NASM" > "$S9/build/build.ninja"
drive "$NN" "$TASK" "$S9/build" yadif.o > "$D/nasm.json" \
  || { echo "NO ANSWER: the nasm drive did not emit a derivation"; tail -3 "$S9/build/drive.err"; exit 2; }
N_INC=$(carries "$D/nasm.json" 'x86inc\.asm')

# ---- ARM 10: a library's SONAME LINK made by a sibling edge -------------
# MEASURED 2026-10-16 on onetbb 2022.3.0 (task `06gw256r1a7k8v0h6khxqdr906riaysn`):
# the test executable's link carried `libtbbmalloc.so.2.17` but not
# `libtbbmalloc.so.2`, which a library it links names in DT_NEEDED and which
# only the CMAKE_SYMLINK_LIBRARY edge declares; ld died `undefined reference
# to scalable_malloc`. The edge shapes are onetbb's own build.ninja lines:
# the test library order-only on the namelink, the executable on the test
# library alone.
S10=$D/soname; mkdir -p "$S10/build/lib"
cat > "$S10/build/build.ninja" <<NINJA
rule run
  command = \$cmd
build lib/libm.so.2.17: run
  cmd = touch lib/libm.so.2.17
build lib/libm.so.2 lib/libm.so: run lib/libm.so.2.17
  cmd = cd $S10/build/lib && $CMAKE_BIN -E cmake_symlink_library libm.so.2.17 libm.so.2 libm.so
build lib/libt.so: run | lib/libm.so.2.17 || lib/libm.so
  cmd = touch lib/libt.so
build lib/t: run | lib/libt.so || lib/libt.so
  cmd = touch lib/t
build stamp: run || lib/libm.so
  cmd = touch stamp
build lib/d: run | lib/libm.so.2.17 || stamp
  cmd = touch lib/d
NINJA
( cd "$S10/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$CMAKE_BIN_DIR" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv lib/t > "$D/soname.json" 2>"$S10/build/drive.err"
) || { echo "NO ANSWER: the soname-link drive did not emit a derivation"; tail -3 "$S10/build/drive.err"; exit 2; }
L_REAL=$(carries "$D/soname.json" 'libm\.so\.2\.17')
L_SONAME=$(carries "$D/soname.json" 'lib/libm\.so\.2[^.]')
# THE BANKED SHAPE: a task handed the library DIRECTLY names it by path and
# must NOT gain the soname link, or every such link already built re-keys.
# The stamp makes the symlink edge a dependency, so it is REGISTERED before
# `d` as in a whole-graph build; without it the map is empty in every
# version and this control cannot fail.
( cd "$S10/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$CMAKE_BIN_DIR" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv lib/d > "$D/soname.direct.json" 2>"$S10/build/drive.err"
) || { echo "NO ANSWER: the direct soname drive did not emit a derivation"; exit 2; }
L_DIRECT=$(carries "$D/soname.direct.json" 'lib/libm\.so\.2[^.]')
L_DIRECT_REAL=$(carries "$D/soname.direct.json" 'libm\.so\.2\.17')

# ---- ARM 11: vapigen's `<metadatadir>/<Namespace>.metadata` -------------
# MEASURED 2026-10-16 on packagekit (task `rh67f8sz356b7b9m8h096iwjyw3c6af4`):
# `vapigen --metadatadir=/build/source/lib .../PackageKitGlib-1.0.gir` never
# saw `PackageKitGlib-1.0.metadata`, whose `ErrorEnum`/`DistroUpgradeEnum`
# renames resolve the two name clashes, and rejected both constructors. The
# file is opened by NAME; no argument spells it. The `-1.0` is in the fixture
# on purpose: the reader's first version took `.0` for the extension.
VALA=$(px vala)
[ -x "$VALA/bin/vapigen" ] || { echo "NO ANSWER: vapigen did not resolve, so arm 11 cannot run"; exit 2; }
S11=$D/vapigen; mkdir -p "$S11/src/lib" "$S11/src/build/lib"
printf 'ErrorEnum name="ErrorEnum"\n' > "$S11/src/lib/Pk-1.0.metadata"
printf '<repository/>\n' > "$S11/src/build/lib/Pk-1.0.gir"
printf 'rule vapi\n  command = %s/bin/vapigen --library=pk --directory=%s/src/build/lib --metadatadir=%s/src/lib %s/src/build/lib/Pk-1.0.gir\nbuild lib/pk.vapi: vapi lib/Pk-1.0.gir\n' \
  "$VALA" "$S11" "$S11" "$S11" > "$S11/src/build/build.ninja"
drive "$NN" "$TASK" "$S11/src/build" lib/pk.vapi > "$D/vapigen.json" \
  || { echo "NO ANSWER: the vapigen drive did not emit a derivation"; tail -3 "$S11/src/build/drive.err"; exit 2; }
V_MD=$(carries "$D/vapigen.json" 'Pk-1\.0\.metadata')
V_GIR=$(carries "$D/vapigen.json" 'Pk-1\.0\.gir')

# ---- ARM 12: a generated SOURCE the TU includes, reached through a phony -
# MEASURED 2026-10-16 on qtbase 6.11.2 (tasks `yxic3b85`, `47wvhj14`): the
# moc edge produces `moc_qobject.cpp` and `moc_qobject.cpp.json` together and
# reaches the compile only through `cmake_object_order_depends_target_Core`;
# the `.json` was carried and the `.cpp` dropped by the compile-artifact
# filter, and `#include "moc_qobject.cpp"` died. The sibling `moc_other.cpp`
# the TU does NOT include must stay dropped, or perfetto's `.gen.cc` world
# rides into every TU again - that is this arm's own control.
S12=$D/mocinc; mkdir -p "$S12/build" "$S12/src"
printf '#include "moc_qobject.cpp"\nint main(void){return 0;}\n' > "$S12/src/qobject.cpp"
cat > "$S12/build/build.ninja" <<EOF
rule gen
  command = touch \$out
rule cxx
  command = gcc -I. -c \$in -o \$out
  deps = gcc
  depfile = \$out.d
build moc_qobject.cpp moc_qobject.cpp.json: gen
build moc_other.cpp: gen
build cmake_object_order_depends_target_T: phony moc_qobject.cpp.json moc_other.cpp
build qobject.o: cxx ../src/qobject.cpp || cmake_object_order_depends_target_T
EOF
drive "$NN" "$TASK" "$S12/build" qobject.o > "$D/mocinc.json" \
  || { echo "NO ANSWER: the moc-include drive did not emit a derivation"; tail -3 "$S12/build/drive.err"; exit 2; }
M_INC=$(carries "$D/mocinc.json" 'moc_qobject\.cpp[^.]')
M_JSON=$(carries "$D/mocinc.json" 'moc_qobject\.cpp\.json')
M_OTHER=$(carries "$D/mocinc.json" 'moc_other\.cpp')
echo "mocinc moc_qobject.cpp here=$M_INC json=$M_JSON other=$M_OTHER"

# ---- ARM 13: GETTEXTDATADIRS reaches a msgfmt task and NO other ------------
# MEASURED 2026-10-16 on colord 1.4.8 (`igix4pvq`) and malcontent
# (`i7f5q41d`): msgfmt died `cannot locate ITS rules for <x>.policy.in` with
# polkit's `share/gettext/its/polkit.{its,loc}` in `srcs` and the variable
# gettext's env hook exports ABSENT from the task's 13 env keys. The forward
# is COMMAND-SCOPED: a compile or a swig task in the same build must not
# gain the variable or its store paths, or every banked task in every
# gettext-bearing build re-keys. A real store path, added here, so a collect
# cannot turn this arm into NO ANSWER.
mkdir -p "$D/gtd/its"; printf '<its/>\n' > "$D/gtd/its/polkit.its"
GTD_STORE=$(nix --extra-experimental-features "$FEAT" store add --name gettext-data "$D/gtd")
[ -n "$GTD_STORE" ] || { echo "NO ANSWER: nix store add produced no path for arm 13"; exit 2; }
GETTEXTDATADIRS="$GTD_STORE" drive "$NN" "$TASK" "$S2/build" out.xml > "$D/gtd.json" \
  || { echo "NO ANSWER: the ITS drive with GETTEXTDATADIRS set did not emit a derivation"; exit 2; }
GETTEXTDATADIRS="$GTD_STORE" drive "$NN" "$TASK" "$S1/build" nvme_wrap.c > "$D/gtd.ctl.json" \
  || { echo "NO ANSWER: the swig drive with GETTEXTDATADIRS set did not emit a derivation"; exit 2; }
G_ENV=$(carries "$D/gtd.json" '"GETTEXTDATADIRS"')
G_SRC=$(carries "$D/gtd.json" "${GTD_STORE##*/}")
G_CTL=$(carries "$D/gtd.ctl.json" 'GETTEXTDATADIRS\|'"${GTD_STORE##*/}")
echo "gettextdatadirs msgfmt env=$G_ENV src=$G_SRC  swig(control)=$G_CTL"

# ---- ARM 14: the uninstalled gir a typelib's gir INCLUDES -----------------
# MEASURED 2026-10-16 on gnome-desktop 44.5 (`ll5hqs1y`): `g-ir-compiler
# GnomeBG-4.0.gir --includedir=<build>/libgnome-desktop` died `Could not find
# GIR file 'GnomeDesktop-4.0.gir'`; the typelib edge declares its own gir
# alone (14 inputs), and the include is spelled only on the SCANNER's edge as
# `--include-uninstalled=<path>`. MESON SPELLS IT RELATIVE TO THE BUILD DIR
# (the real scanner drv `j6lplawg`: `libgnome-desktop/GnomeDesktop-4.0.gir`);
# the first fixture spelled it absolute, the fix took only that spelling, and
# the round of 2026-10-16 failed on the real one with the fix mounted. B is
# the production spelling (subject), C the absolute one (kept covered).
# Commands are never run under -t drv; the programs never run.
S14=$D/girinc2; mkdir -p "$S14/build/lib" "$S14/src"
printf '#!/bin/sh\n: > "$1"\n' > "$S14/g-ir-scanner"; cp "$S14/g-ir-scanner" "$S14/g-ir-compiler"
chmod +x "$S14/g-ir-scanner" "$S14/g-ir-compiler"
cat > "$S14/build/build.ninja" <<EOF
rule scan
  command = $S14/g-ir-scanner --namespace=\$ns --output \$out \$incl
rule tc
  command = $S14/g-ir-compiler \$in --output \$out --includedir=$S14/build/lib
build lib/B-1.0.gir: scan
  ns = B
  incl =
build lib/C-1.0.gir: scan
  ns = C
  incl =
build lib/A-1.0.gir: scan | lib/B-1.0.gir lib/C-1.0.gir
  ns = A
  incl = --include-uninstalled=lib/B-1.0.gir --include-uninstalled=$S14/build/lib/C-1.0.gir
build lib/A-1.0.typelib: tc lib/A-1.0.gir
EOF
drive "$NN" "$TASK" "$S14/build" lib/A-1.0.typelib > "$D/girinc2.json" \
  || { echo "NO ANSWER: the typelib drive did not emit a derivation"; tail -3 "$S14/build/drive.err"; exit 2; }
T_A=$(carries "$D/girinc2.json" 'lib/A-1\.0\.gir')
T_B=$(carries "$D/girinc2.json" 'lib/B-1\.0\.gir')
T_C=$(carries "$D/girinc2.json" 'lib/C-1\.0\.gir')
echo "typelib includes own gir=$T_A included gir relative=$T_B absolute=$T_C"

# ---- ARM 15: a directory compiled in by a define, opened by the binary a
# link edge RUNS (gtest discovery) ------------------------------------------
# MEASURED 2026-10-16 on libjxl (`3ij3xhpl`): `-DTEST_DATA_PATH=<src>/testdata`
# sits on test_utils.cc's compile edge, rides the object into
# libjxl_testlib-internal.a, and gain_map_test's link edge runs the binary
# (GoogleTestAddTests.cmake POST_BUILD), which opens the directory and traps.
# The define must follow object -> archive -> link, and ONLY the edge that
# runs the binary carries the directory: the compile is the control. THE
# ARCHIVE IS AN IMPLICIT INPUT OF THE LINK, as CMake writes it (`| lib/x.a`
# with the name in LINK_LIBRARIES, real edge `az5f2s1p`); the first fixture
# made it explicit, the fix walked explicit inputs only, and the round of
# 2026-10-16 failed with that fix mounted.
S15=$D/pathdef; mkdir -p "$S15/build/lib" "$S15/build/tests" "$S15/src/testdata"
printf 'icc\n' > "$S15/src/testdata/scRGB-v2.icc"
printf 'int seed(void){return 0;}\n' > "$S15/src/test_utils.cc"
printf 'int main(void){return 0;}\n' > "$S15/src/t.cc"
GTA=$(ls "$CM"/share/cmake-*/Modules/GoogleTestAddTests.cmake | head -1)
[ -f "$GTA" ] || { echo "NO ANSWER: GoogleTestAddTests.cmake not in cmake's share, so arm 15 cannot run"; exit 2; }
# CMake 4 writes `<test>_<hash>_discovery.cmake` at generate time and the
# link runs THAT with -P; its first line includes the module (real script
# `gain_map_test_9cf322f2_discovery.cmake`). The module's name is never on
# the command line; the first fixture put it there and the trigger matched
# it, so production never fired.
printf 'include("%s")\ngtest_discover_tests_impl(\n  TEST_TARGET [==[t]==]\n  TEST_EXECUTABLE [==[%s/build/tests/t]==]\n)\n' "$GTA" "$S15" > "$S15/build/tests/t_deadbeef_discovery.cmake"
cat > "$S15/build/build.ninja" <<EOF
rule cxxdef
  command = g++ -DTEST_DATA_PATH=\\"$S15/src/testdata\\" -c \$in -o \$out
  deps = gcc
  depfile = \$out.d
rule cxx
  command = g++ -c \$in -o \$out
  deps = gcc
  depfile = \$out.d
rule ar
  command = $CC/bin/ar qc \$out \$in
rule link
  command = g++ \$in -o \$out \$LINK_LIBRARIES && cd $S15/build/tests && $CMAKE_BIN -P $S15/build/tests/t_deadbeef_discovery.cmake --
build lib/test_utils.o: cxxdef ../src/test_utils.cc
build lib/libtestlib.a: ar lib/test_utils.o
build tests/t.o: cxx ../src/t.cc
build tests/t: link tests/t.o | lib/libtestlib.a || lib/libtestlib.a
  LINK_LIBRARIES = lib/libtestlib.a
EOF
drive "$NN" "$TASK" "$S15/build" tests/t > "$D/pathdef.json" \
  || { echo "NO ANSWER: the gtest-link drive did not emit a derivation"; tail -3 "$S15/build/drive.err"; exit 2; }
D_LINK=$(carries "$D/pathdef.json" 'testdata/scRGB-v2\.icc')
drive "$NN" "$TASK" "$S15/build" lib/test_utils.o > "$D/pathdef.ctl.json" \
  || { echo "NO ANSWER: the define compile drive did not emit a derivation"; exit 2; }
D_CTL=$(carries "$D/pathdef.ctl.json" 'testdata/scRGB-v2\.icc')
echo "pathdef link carries testdata=$D_LINK  compile(control)=$D_CTL"

# ---- ARM 16: the content files a gi-docgen TOML names ----------------------
# MEASURED 2026-10-17 on libgweather 4.6.0 (task `zdrin8s7`, ninja route,
# driver `wmp9qgyj`): `gi-docgen generate --config doc/libgweather.toml
# --content-dir=<src>/doc <gir>` died `Content file libgweather-logo.svg not
# found in any content directory`. meson declares the TOML and the pages
# listed as `depend_files`; the TOML's `content_images` and `urlmap_file`
# are read by the tool alone. Argv copied from the drv's `args`; the page is
# declared (floor), the image and the urlmap are the subject. The TOML sits
# in the BUILD dir (configure_file), the content dir in the SOURCE tree.
S16=$D/gidoc; mkdir -p "$S16/build/doc" "$S16/build/lib" "$S16/doc"
printf '#!/bin/sh\nmkdir -p "$3"\n' > "$S16/gi-docgen"; chmod +x "$S16/gi-docgen"
: > "$S16/build/lib/X-1.0.gir"
printf '# page\n' > "$S16/doc/page.md"; printf '<svg/>\n' > "$S16/doc/logo.svg"; printf '[]\n' > "$S16/doc/urlmap.js"
cat > "$S16/build/doc/x.toml" <<EOF
[library]
namespace = "X"
logo_url = "logo.svg"

[extra]
urlmap_file = "urlmap.js"
content_files = [
  "page.md",
]
content_images = [
  "logo.svg",
]
EOF
cat > "$S16/build/build.ninja" <<EOF
rule gidoc
  command = $S16/gi-docgen generate --quiet --fatal-warnings --config doc/x.toml --output-dir=doc/X-1.0 --no-namespace-dir --content-dir=$S16/doc lib/X-1.0.gir
build doc/X-doc: gidoc doc/x.toml lib/X-1.0.gir | ../doc/page.md
EOF
drive "$NN" "$TASK" "$S16/build" doc/X-doc > "$D/gidoc.json" \
  || { echo "NO ANSWER: the gi-docgen drive did not emit a derivation"; tail -3 "$S16/build/drive.err"; exit 2; }
G_PAGE=$(carries "$D/gidoc.json" 'doc/page\.md')
G_IMG=$(carries "$D/gidoc.json" 'doc/logo\.svg')
G_MAP=$(carries "$D/gidoc.json" 'doc/urlmap\.js')
echo "gi-docgen carries page(floor)=$G_PAGE image=$G_IMG urlmap=$G_MAP"

# ---- ARM 17: the files a Doxyfile names, resolved against the cwd -----------
# MEASURED 2026-09-26 on rapidjson (consumer ledger, task `1yyv38wq`):
# `cd /build/source && doxygen /build/source/build/doc/Doxyfile` died
# `header file './doc/misc/header.html' does not exist`; the edge declared
# the Doxyfile and 28 generated files, nothing under `doc/misc`. doxygen
# resolves against its CWD, not the Doxyfile's dir (proven both ways there).
# Argv shape from the ledger and from libjxl's kept tree (`cd <dir> &&
# doxygen <abs Doxyfile>`). The Doxyfile is the declared floor; the header
# (a file) and the include dir (a directory) are the subject.
S17=$D/doxy; mkdir -p "$S17/build/doc" "$S17/doc/misc" "$S17/include/rj"
printf '#!/bin/sh\nmkdir -p html\n' > "$S17/doxygen"; chmod +x "$S17/doxygen"
printf '<html/>\n' > "$S17/doc/misc/header.html"; printf '# readme\n' > "$S17/readme.md"
printf '#define RJ 1\n' > "$S17/include/rj/rj.h"
cat > "$S17/build/doc/Doxyfile" <<EOF
INPUT                  = readme.md \\
                         include/
RECURSIVE              = YES
HTML_HEADER            = ./doc/misc/header.html
HTML_FOOTER            =
EOF
cat > "$S17/build/build.ninja" <<EOF
rule doxy
  command = cd $S17 && $S17/doxygen $S17/build/doc/Doxyfile
build doc/html: doxy doc/Doxyfile
EOF
drive "$NN" "$TASK" "$S17/build" doc/html > "$D/doxy.json" \
  || { echo "NO ANSWER: the doxygen drive did not emit a derivation"; tail -3 "$S17/build/drive.err"; exit 2; }
X_CFG=$(carries "$D/doxy.json" 'doc/Doxyfile')
X_HDR=$(carries "$D/doxy.json" 'doc/misc/header\.html')
X_INC=$(carries "$D/doxy.json" 'include/rj/rj\.h')
echo "doxygen carries Doxyfile(floor)=$X_CFG header=$X_HDR include-dir-file=$X_INC"
# The same reader when a WRAPPER runs doxygen elsewhere. MEASURED 2026-12-17
# on libxkbcommon 1.13.2 (B, nixpkgs 39b5f66b): meson's doc edge runs
# `scripts/doxygen-wrapper <doxygen> <build>/Doxyfile <srcdir>`, the wrapper
# does `cd <srcdir>`, and `EXAMPLE_PATH = test` names `<srcdir>/test`; the
# FAQ's `@snippet "test/modifiers.c"` rendered as an empty fragment.
S17W=$D/doxywrap; mkdir -p "$S17W/build" "$S17W/scripts" "$S17W/test"
printf '#!/bin/sh\ncd "$3" && exec "$1" "$2"\n' > "$S17W/scripts/doxygen-wrapper"
printf '#!/bin/sh\nmkdir -p html\n' > "$S17W/doxygen"
chmod +x "$S17W/scripts/doxygen-wrapper" "$S17W/doxygen"
printf 'int x;\n' > "$S17W/test/modifiers.c"
printf 'INPUT = doc/faq.md\nRECURSIVE = YES\nEXAMPLE_PATH = test\n' > "$S17W/build/Doxyfile"
cat > "$S17W/build/build.ninja" <<EOF
rule doxywrap
  command = $S17W/scripts/doxygen-wrapper $S17W/doxygen $S17W/build/Doxyfile $S17W
build html: doxywrap Doxyfile
EOF
drive "$NN" "$TASK" "$S17W/build" html > "$D/doxywrap.json" \
  || { echo "NO ANSWER: the wrapped doxygen drive did not emit a derivation"; tail -3 "$S17W/build/drive.err"; exit 2; }
XW_CFG=$(carries "$D/doxywrap.json" 'Doxyfile')
XW_EX=$(carries_inputs "$D/doxywrap.json" 'test/modifiers.c')
echo "wrapped doxygen carries Doxyfile(floor)=$XW_CFG example=$XW_EX"

# ---- ARM 18: the HEADERS and SOURCES an AutogenInfo.json lists ------------
# MEASURED 2026-10-16 on qtbase 6.11.2 (KDE round, task `cckhnws9`): the
# `QTlsBackendCertOnlyPlugin` autogen edge died `The header file
# "SRC:/src/plugins/tls/shared/qasn1element_p.h" does not exist`: the plan's
# HEADERS list names a file in a SIBLING of the target's source dir, which no
# MOC_INCLUDES directory covers. Argv shape from that task's drv (`cd <build
# subdir> && cmake -E cmake_autogen <abs AutogenInfo.json> Release && cmake -E
# touch <abs timestamp>`); entry shape `[path, flags, ...]` from qtbase's kept
# Core plan. own.h rides the MOC_INCLUDES directory route (the floor); the
# sibling header is the subject.
S18=$D/autogen; A18=$S18/build/src/tls/certonly/CMakeFiles/P_autogen.dir
mkdir -p "$S18/src/tls/certonly" "$S18/src/tls/shared" "$A18" "$S18/build/src/tls/certonly/P_autogen"
printf '#pragma once\n' > "$S18/src/tls/certonly/own.h"
printf 'int c;\n' > "$S18/src/tls/certonly/cert.cpp"
printf '#pragma once\n' > "$S18/src/tls/shared/asn_p.h"
cat > "$A18/AutogenInfo.json" <<EOF
{
  "HEADERS": [["$S18/src/tls/shared/asn_p.h", "Mu", "X/moc_asn_p.cpp", null]],
  "SOURCES": [["$S18/src/tls/certonly/cert.cpp", "Mu", null]],
  "MOC_INCLUDES": ["$S18/src/tls/certonly"],
  "CMAKE_SOURCE_DIR": "$S18",
  "CMAKE_BINARY_DIR": "$S18/build"
}
EOF
cat > "$S18/build/build.ninja" <<EOF
rule ag
  command = cd $S18/build/src/tls/certonly && $CMAKE_BIN -E cmake_autogen $A18/AutogenInfo.json Release && $CMAKE_BIN -E touch $S18/build/src/tls/certonly/P_autogen/timestamp
build src/tls/certonly/P_autogen/timestamp: ag src/tls/certonly/CMakeFiles/P_autogen.dir/AutogenInfo.json
EOF
drive "$NN" "$TASK" "$S18/build" src/tls/certonly/P_autogen/timestamp > "$D/autogen.json" \
  || { echo "NO ANSWER: the autogen drive did not emit a derivation"; tail -3 "$S18/build/drive.err"; exit 2; }
A_OWN=$(carries "$D/autogen.json" 'certonly/own\.h')
A_SIB=$(carries "$D/autogen.json" 'tls/shared/asn_p\.h')
echo "autogen carries own.h(floor)=$A_OWN sibling-header=$A_SIB"

# ---- ARM 18e: what an autogen plan's headers include ----------------------
# moc drops a header it does not find in silence and writes other code: in
# plasma-desktop 6.8.4 `tabletsmodel.h` includes `inputdevice.h` of another
# target, and that the `InputDevice_interface.h` its library's edge generates;
# without it `moc_tabletsmodel.cpp` registered no `QDBusMessage`. The plan
# lists m.h alone. gen_i.h is an output of another edge, which the library the
# autogen edge waits for reads; far.h lies where no MOC_INCLUDES entry leads.
S18E=$D/autogen4; A18E=$S18E/build/m/CMakeFiles/M_autogen.dir
mkdir -p "$S18E/src/m" "$S18E/src/far" "$A18E" "$S18E/build/m/M_autogen" "$S18E/build/lib"
printf '#include "../far/far.h"\n#include "gen_i.h"\n' > "$S18E/src/m/m.h"
printf '#pragma once\n' > "$S18E/src/far/far.h"
printf '#pragma once\n' > "$S18E/src/far/unread.h"
printf 'int c;\n' > "$S18E/src/m/m.cpp"
cat > "$A18E/AutogenInfo.json" <<EOF
{
  "HEADERS": [["$S18E/src/m/m.h", "Mu", "X/moc_m.cpp", null]],
  "SOURCES": [["$S18E/src/m/m.cpp", "Mu", null]],
  "MOC_INCLUDES": ["$S18E/src/m", "$S18E/build/lib"],
  "CMAKE_SOURCE_DIR": "$S18E",
  "CMAKE_BINARY_DIR": "$S18E/build"
}
EOF
cat > "$S18E/build/build.ninja" <<EOF
rule gen
  command = $CU/bin/cp \$in \$out
rule ag
  command = cd $S18E/build/m && $CMAKE_BIN -E cmake_autogen $A18E/AutogenInfo.json Release && $CMAKE_BIN -E touch $S18E/build/m/M_autogen/timestamp
build lib/gen_i.h: gen ../src/far/unread.h
build lib/l.a: gen lib/gen_i.h
build m/M_autogen/timestamp: ag m/CMakeFiles/M_autogen.dir/AutogenInfo.json || lib/l.a
EOF
drive "$NN" "$TASK" "$S18E/build" m/M_autogen/timestamp > "$D/autogen4.json" \
  || { echo "NO ANSWER: the autogen include drive did not emit a derivation"; tail -3 "$S18E/build/drive.err"; exit 2; }
E_OWN=$(carries_inputs "$D/autogen4.json" 'src/m/m.h')
E_GEN=$(carries_inputs "$D/autogen4.json" 'lib/gen_i.h')
E_FAR=$(carries_inputs "$D/autogen4.json" 'src/far/far.h')
E_NOT=$(carries_inputs "$D/autogen4.json" 'src/far/unread.h')
echo "autogen includes carries m.h(floor)=$E_OWN generated=$E_GEN far=$E_FAR unread=$E_NOT"

# ---- ARM 18b: an autogen edge's own earlier output, on a second pass ------
# MEASURED 2026-10-17 on qtbase 6.11.2 (task `kw0ja5vj`, the shim's install
# pass): the plan's MOC_INCLUDES names the target's own build dir, so the walk
# reached `<T>_autogen/include` that the plain pass had placed, and moc died
# EACCES x144 on its own outputs placed read-only. The subject is the placed
# moc file and ParseCache.txt beneath the edge's two autogen trees; the plan
# must survive (it lives beneath one of them) and a configure file in the
# walked dir is the floor that proves the walk ran.
S18B=$D/autogen2; B18=$S18B/build/src/core; A18B=$B18/CMakeFiles/Q_autogen.dir
mkdir -p "$S18B/src/core" "$A18B" "$B18/Q_autogen/include"
printf 'int q;\n' > "$S18B/src/core/q.cpp"
printf '#define CFG 1\n' > "$B18/cfg.h"
printf '/* moc */\n' > "$B18/Q_autogen/include/moc_q.cpp"
printf 'cache\n' > "$A18B/ParseCache.txt"
cat > "$A18B/AutogenInfo.json" <<EOF
{
  "SOURCES": [["$S18B/src/core/q.cpp", "Mu", null]],
  "MOC_INCLUDES": ["$B18"],
  "CMAKE_SOURCE_DIR": "$S18B",
  "CMAKE_BINARY_DIR": "$S18B/build"
}
EOF
cat > "$S18B/build/build.ninja" <<EOF
rule ag
  command = cd $B18 && $CMAKE_BIN -E cmake_autogen $A18B/AutogenInfo.json Release && $CMAKE_BIN -E touch $B18/Q_autogen/timestamp
build src/core/Q_autogen/timestamp src/core/Q_autogen/mocs_compilation.cpp: ag src/core/CMakeFiles/Q_autogen.dir/AutogenInfo.json
EOF
drive "$NN" "$TASK" "$S18B/build" src/core/Q_autogen/timestamp > "$D/autogen2.json" \
  || { echo "NO ANSWER: the second-pass autogen drive did not emit a derivation"; tail -3 "$S18B/build/drive.err"; exit 2; }
B_CFG=$(carries "$D/autogen2.json" 'src/core/cfg\.h')
B_PLAN=$(carries "$D/autogen2.json" 'Q_autogen\.dir/AutogenInfo\.json')
B_MOC=$(carries "$D/autogen2.json" 'Q_autogen/include/moc_q\.cpp')
B_CACHE=$(carries "$D/autogen2.json" 'Q_autogen\.dir/ParseCache\.txt')
# No older driver can be the control: `-t drv` refused this edge until its
# trees stopped counting as targets. The driver says what it dropped instead,
# and nothing dropped means the walk never reached the placed files.
B_DROP=$(command grep -c 'beneath this edge.s autogen trees dropped' "$S18B/build/drive.err")
echo "autogen pass 2 carries cfg.h(floor)=$B_CFG plan=$B_PLAN own-moc=$B_MOC own-cache=$B_CACHE dropped-line=$B_DROP"

# ---- ARM 18c: a syncqt edge's own earlier output, on a second pass -------
# MEASURED 2026-10-17 on qtbase 6.11.2 (task `3i6i6j4p`, the shim's install
# pass): the walk swept `include/QtWaylandGlobal/QtWaylandGlobalVersion`,
# which the plain pass's syncqt had written and nothing declares, back into
# the same edge as a read-only store link, and syncqt died "Unable to write
# header file alias". Configure writes `<Module>Depends` into the same tree
# BEFORE build.ninja; that file is the floor, the placed alias and the
# staging copy (newer than build.ninja) are the subject. The mtimes are set
# explicitly because the drop's boundary is the manifest's mtime.
# THE BLANKET IS THE ROUTE production took (7436 inputs), so this one drive
# turns it back on; every other arm keeps it off.
S18C=$D/syncqt2; B18C=$S18C/build; I18C=$B18C/include/QtX
mkdir -p "$I18C/.syncqt_staging" "$B18C/src/x"
printf '#include <QtCore/QtCore>\n' > "$I18C/QtXDepends"
printf '#include "qtxversion.h"\n' > "$I18C/QtXVersion"
printf '#include "qtxversion.h"\n' > "$I18C/.syncqt_staging/QtXVersion"
cat > "$B18C/build.ninja" <<EOF
rule sq
  command = cd $B18C && $CMAKE_BIN -E touch include/QtX/QtX src/x/X_syncqt_timestamp
build include/QtX/QtX src/x/X_syncqt_timestamp: sq
EOF
touch -d '-2 hours' "$I18C/QtXDepends"
touch -d '-1 hour' "$B18C/build.ninja"
DRIVE_IMPLICIT_LIMIT=100000 drive "$NN" "$TASK" "$B18C" src/x/X_syncqt_timestamp > "$D/syncqt2.json" \
  || { echo "NO ANSWER: the second-pass syncqt drive did not emit a derivation"; tail -3 "$B18C/drive.err"; exit 2; }
C18_DEP=$(carries "$D/syncqt2.json" 'include/QtX/QtXDepends')
C18_VER=$(carries "$D/syncqt2.json" 'include/QtX/QtXVersion')
C18_STG=$(carries "$D/syncqt2.json" 'syncqt_staging/QtXVersion')
echo "syncqt pass 2 carries Depends(floor)=$C18_DEP own-alias=$C18_VER own-staging=$C18_STG"
# ARM 18c: the configure-time Depends is the floor; the alias and staging
# copy an earlier pass placed are the subject. Scored HERE, beside its drive,
# so a later arm that exits early (ARM 21: NO ANSWER) cannot shadow it. A pin older than the fix
# carries both, which is the control that the fixture models the class.
if [ "${C18_DEP:-0}" -lt 1 ]; then
  echo "FAIL: the second-pass syncqt task lost its configure-time Depends (dep=$C18_DEP)"
  exit 1
fi
if [ "${C18_VER:-0}" -ge 1 ] || [ "${C18_STG:-0}" -ge 1 ]; then
  echo "FAIL: a syncqt edge carries its own earlier output as an input (alias=$C18_VER staging=$C18_STG) - syncqt cannot rewrite a store link"
  exit 1
fi

# ---- ARM 18d: an autogen plan dir inside the build dir over DATA_DIR_CAP --
# MEASURED on qtwebengine 6.14.0 (round 6fd3wbd5, iter1.log:105060-105062):
# the WebEngineCore autogen edge ABORTED the round, "dir arg .../src/core/
# Release/x86_64/gen holds more than 8192 files and contains no importable
# python package": the plan's MOC_INCLUDES names the 65,226-file gn output
# dir. Since 0256459 such a plan carries the transitive include closure of its
# HEADERS/SOURCES under every over-cap plan dir instead. The source header is
# the floor; the two headers it reaches through the big dir (one directly, one
# transitively) are the subject; a filler file nothing includes must NOT be
# carried (the closure, not the dir). The control is 0256459^, which must
# refuse the edge with that message, or the fixture does not model the class.
S18D=$D/autogen3; B18D=$S18D/build; G18D=$B18D/gen; A18D=$B18D/CMakeFiles/W_autogen.dir
mkdir -p "$S18D/src/w" "$G18D" "$A18D" "$B18D/W_autogen"
printf '#include "reach_a.h"\n' > "$S18D/src/w/w.h"
printf '#include "reach_b.h"\n' > "$G18D/reach_a.h"
printf '#pragma once\n' > "$G18D/reach_b.h"
i=0; while [ "$i" -lt 8200 ]; do : > "$G18D/f$i.h"; i=$((i + 1)); done
cat > "$A18D/AutogenInfo.json" <<EOF
{
  "HEADERS": [["$S18D/src/w/w.h", "Mu", "X/moc_w.cpp", null]],
  "MOC_INCLUDES": ["$G18D", "$S18D/src/w"],
  "CMAKE_SOURCE_DIR": "$S18D",
  "CMAKE_BINARY_DIR": "$B18D"
}
EOF
cat > "$B18D/build.ninja" <<EOF
rule ag
  command = cd $B18D && $CMAKE_BIN -E cmake_autogen $A18D/AutogenInfo.json Release && $CMAKE_BIN -E touch $B18D/W_autogen/timestamp
build W_autogen/timestamp W_autogen/mocs_compilation.cpp: ag CMakeFiles/W_autogen.dir/AutogenInfo.json
EOF
AGC_REFUSAL='holds more than [0-9]* files and contains no importable python package'
if ! drive "$NN" "$TASK" "$B18D" W_autogen/timestamp > "$D/autogen3.json"; then
  if command grep -q "$AGC_REFUSAL" "$B18D/drive.err"; then
    echo "FAIL: an autogen plan dir over DATA_DIR_CAP still refuses the edge"; tail -3 "$B18D/drive.err"; exit 1
  fi
  echo "NO ANSWER: the over-cap autogen drive did not emit a derivation"; tail -3 "$B18D/drive.err"; exit 2
fi
D18_SRC=$(carries_inputs "$D/autogen3.json" 'src/w/w.h')
D18_A=$(carries_inputs "$D/autogen3.json" 'gen/reach_a.h')
D18_B=$(carries_inputs "$D/autogen3.json" 'gen/reach_b.h')
D18_FILL=$(carries_inputs "$D/autogen3.json" 'gen/f')
drive "$AGC_DRV" "$AGC_TASK" "$B18D" W_autogen/timestamp > "$D/autogen3.ctl.json"; D18_CTL_RC=$?
D18_CTL_REF=$(command grep -c "$AGC_REFUSAL" "$B18D/drive.err" 2>/dev/null); D18_CTL_REF=${D18_CTL_REF:-0}
echo "autogen over-cap carries w.h(floor)=$D18_SRC reach_a=$D18_A reach_b=$D18_B filler=$D18_FILL  control($AGC_REV): rc=$D18_CTL_RC refused=$D18_CTL_REF"
# Scored HERE, beside its drive, like ARM 18c.
if [ "$D18_CTL_RC" -eq 0 ] || [ "$D18_CTL_REF" -lt 1 ]; then
  echo "NO ANSWER: the control driver did not refuse the over-cap plan dir, so the fixture does not model the class"; exit 2
fi
if [ "${D18_SRC:-0}" -lt 1 ]; then
  echo "NO ANSWER: the over-cap autogen fixture does not carry its HEADERS file, so it is broken"; exit 2
fi
if [ "${D18_A:-0}" -lt 1 ] || [ "${D18_B:-0}" -lt 1 ]; then
  echo "FAIL: a header the plan reaches through an over-cap dir is not carried (direct=$D18_A transitive=$D18_B)"; exit 1
fi
if [ "${D18_FILL:-0}" -ge 1 ]; then
  echo "FAIL: the over-cap dir is carried past the include closure ($D18_FILL filler file(s))"; exit 1
fi

# ---- ARM 19: a `cmake -P` script's COMPOSED includes, read in order -------
# opencv 4.13.0's `opencv4.pc` edge runs
# `cd <build> && cmake -DCMAKE_HELPER_SCRIPT=<build>/OpenCVGenPkgConfig.info.cmake
# -P <src>/cmake/OpenCVGenPkgconfig.cmake`. The script does
# `include("${CMAKE_HELPER_SCRIPT}")`, and the helper does
# `set(OpenCV_SOURCE_DIR ...)`. The next include composes from that name, and
# the module it opens includes `vars/EnableModeVars.cmake` through
# `CMAKE_CURRENT_LIST_DIR`. The edge declares the helper alone; before
# `cmake_script_included_paths` the task carried neither the module nor the
# vars file, and cmake stopped with "include could not find requested file".
# `cmake_script_referenced_paths` reads only one level, so the first
# `include` is its floor, and the second, composed from the helper's `set`,
# is the subject. The vars file is the third level, `CMAKE_CURRENT_LIST_DIR`,
# which is the module reader's one-level limit. The script itself is the
# floor: the reader pushes it as an input before the reads below it, so it
# must arrive whatever the fix does.
# MUTATION CHECK: delete the `referenced.extend(cmake_script_included_paths(`
# call and this arm's subject counts read 0, so the arm catches it.
# THE HELPER SITS BESIDE $D, NOT UNDER IT, AND THAT PLACEMENT IS THE ARM.
# The driver textually rewrites every in-tree absolute path in the command
# to a build-dir-relative spelling before the readers see it
# (`rewrite_ancestor_paths_ups`), so a helper under $S19/build would reach
# the reader as the relative `helper.cmake` - and the reader only OPENS an
# absolute expansion, so the helper's `set()` would never fold, the module
# include would never expand, and the arm would read 0 at HEAD for a reason
# that is not about the reader. Production never rewrites: its build dir is
# under /build, where the driver keeps the original argv. A sibling of $D
# shares only /tmp with the build dir, which is below the rewrite's
# 3-component cutoff, so the -D value stays absolute; `same_project_tree`
# still passes on the shared first component. Do not "simplify" the helper
# back under $S19: the arm goes red and the red says nothing.
S19=$D/cmkinc; M19=$S19/src/cmake/vars; H19=$D-helper; mkdir -p "$S19/build" "$S19/src/cmake" "$M19" "$H19"
[ "${KEEP:-}" = 1 ] || trap 'rm -rf "$D" "$H19" "$D-cmkcopy-cef" "$D-vapisib"' EXIT
printf 'set(BUILD_SHARED_LIBS "ON")\nset(OpenCV_SOURCE_DIR "%s")\n' "$S19/src" > "$H19/helper.cmake"
printf 'include(CMakeParseArguments)\ninclude("${CMAKE_CURRENT_LIST_DIR}/vars/EnableModeVars.cmake")\n' > "$S19/src/cmake/OpenCVUtils.cmake"
printf 'enable_mode_vars()\n' > "$M19/EnableModeVars.cmake"
printf 'cmake_policy(SET CMP0012 NEW)\ninclude("${CMAKE_HELPER_SCRIPT}")\ninclude("${OpenCV_SOURCE_DIR}/cmake/OpenCVUtils.cmake")\n' > "$S19/src/cmake/script.cmake"
# The helper arrives as the edge's declared input and through the -D
# definition; the module and the vars file arrive only through the reader.
printf 'rule pc\n  command = %s -DCMAKE_HELPER_SCRIPT=%s/helper.cmake -P %s/src/cmake/script.cmake\nbuild opencv4.pc: pc %s/helper.cmake\n' \
  "$CMAKE_BIN" "$H19" "$S19" "$H19" > "$S19/build/build.ninja"
drive "$NN" "$TASK" "$S19/build" opencv4.pc > "$D/cmkinc.json" \
  || { echo "NO ANSWER: the cmake -P composed-include drive did not emit a derivation"; tail -3 "$S19/build/drive.err"; exit 2; }
C_SCRIPT=$(carries "$D/cmkinc.json" 'cmake/script\.cmake')
C_HELPER=$(carries "$D/cmkinc.json" 'helper\.cmake')
C_MODULE=$(carries "$D/cmkinc.json" 'cmake/OpenCVUtils\.cmake')
C_VARS=$(carries "$D/cmkinc.json" 'vars/EnableModeVars\.cmake')

# ---- ARM 20: the tools a shell script RUNS, resolved on the caller's PATH -
# packagekit 1.4.0's ref.xml edge runs `/bin/sh <src>/spec-to-docbook.sh ...`,
# and the script's line 7 is `xsltproc ${xsl} ${xml} | tail -n +2 >> ${out}`.
# Neither `xsltproc` nor `tail` was on the task's PATH; `tail` is coreutils
# (already carried), `xsltproc` is not, and the pipeline's status was
# `tail`'s, so the edge "succeeded" with a header-only ref.xml that gtk-doc
# rejected at install. `script_bare_programs` reads the script and resolves
# each name it runs on the caller's PATH; a store hit becomes a PATH entry
# and an input. WHAT THIS ASSERTS: the fix inserts the tool's store path as
# an Opaque input (which lands in `inputs.srcs`) AND pushes its `bin` dir
# onto the task's PATH - a fixture that scored the input list alone would
# read the tool here AND at the pin, because arm 4's XDG_DATA_DIRS shape
# carries the closure either way. Arm 7 scores the same shape for the
# unnamed compiler.
#
# `xsltproc` comes from nixpkgs' `libxslt`; its `bin` output is not named in
# the flake, so the store is asked for it the way arm 4 asks for ninja and
# arm 6 for glib-mkenums. THE TOOL MUST BE RESOLVABLE ON THE GATE'S PATH:
# `script_bare_programs` reads the names the script runs and asks the
# caller's PATH for them; the libxslt `bin` dir is appended to the drive's
# PATH so `xsltproc` lands in the store rather than `/usr/bin`, and the
# reader is the only route that carries it into the emitted derivation.
# `tail` is coreutils and arrives always; the xsltproc entry is the one a
# broken reader drops. The subject is the STORE PATH NAME of the libxslt
# bin output, resolved at run time: a version move in nixpkgs moves the
# whole name, and the subject then reads 0 on both sides, which is the
# fixture's own correct answer.
# MUTATION CHECK: delete the `for name in script_bare_programs(cmdline)` loop
# in `build_task_derivation` and `S_XSLT_SRC` and `S_XSLT_PATH` read 0, so
# the arm catches it.
XS=$(px libxslt.bin)
XS_NAME=${XS##*/}
# A missing tool is NO ANSWER for the whole gate, the way arm 4 answers when
# its ninja is absent and arm 6 when its glib-mkenums is: the gate promises
# this arm, and a PASS without it would be coverage nobody has.
[ -n "$XS" ] && [ -x "$XS/bin/xsltproc" ] || { echo "NO ANSWER: nixpkgs' libxslt.bin did not resolve, so arm 20 cannot run"; exit 2; }
S20=$D/s2d; mkdir -p "$S20/build"
printf '#!/bin/sh\nspec_to_docbook_xsl="$1"\ninput_file="$2"\noutput_file="$3"\n\n' > "$S20/build/spec-to-docbook.sh"
printf 'xsltproc ${spec_to_docbook_xsl} ${input_file} | tail -n +2 >> ${output_file}\n' >> "$S20/build/spec-to-docbook.sh"
printf 'rule s2d\n  command = /bin/sh %s/build/spec-to-docbook.sh a.xsl b.xml out.xml\nbuild out.xml: s2d %s/build/spec-to-docbook.sh\n' "$S20" "$S20" > "$S20/build/build.ninja"
( cd "$S20/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$XS/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv out.xml > "$D/s2d.json" 2>"$S20/build/drive.err"
) || { echo "NO ANSWER: the shell-script drive did not emit a derivation"; tail -3 "$S20/build/drive.err"; exit 2; }
S_SCRIPT=$(carries "$D/s2d.json" 'spec-to-docbook\.sh')
# WHAT THIS ASSERTS: the fix inserts the tool's store path as an Opaque
# input (which lands in `inputs.srcs`) AND pushes its `bin` dir onto the
# task's PATH - arm 7 scores the same shape for the unnamed compiler.
# `tail` is coreutils and arrives always; the xsltproc entry is the one a
# broken reader drops. The subject is the STORE PATH NAME of the libxslt
# bin output, resolved at run time: a version move in nixpkgs moves the
# whole name, and the subject then reads 0 on both sides, which is the
# fixture's own correct answer.
S_XSLT_SRC=$(carries "$D/s2d.json" "$XS_NAME")
S_XSLT_PATH=$(python3 -c "
import json,sys
try: d=json.load(open('$D/s2d.json'))
except Exception: print(0); sys.exit()
print(int(any('$XS_NAME/bin' in p for v in d.values() for p in v['env'].get('PATH','').split(':'))))")
# THE NEGATIVE CONTROL: the same script passed to `cat`, which does not run
# it. `cat` is coreutils, already on PATH; the script still arrives as an
# input to `cat`. `script_bare_programs` must read nothing from the
# control's command, so the control must NOT gain the xsltproc PATH entry.
# A drive that adds the entry anyway is carrying the tool from the wrong
# place, and the arm catches it.
S20CTL=$D/s2dctl; mkdir -p "$S20CTL/build"
printf '#!/bin/sh\nspec_to_docbook_xsl="$1"\ninput_file="$2"\noutput_file="$3"\n\n' > "$S20CTL/build/spec-to-docbook.sh"
printf 'xsltproc ${spec_to_docbook_xsl} ${input_file} | tail -n +2 >> ${output_file}\n' >> "$S20CTL/build/spec-to-docbook.sh"
printf 'rule s2dcat\n  command = cat %s/build/spec-to-docbook.sh\nbuild out.xml: s2dcat %s/build/spec-to-docbook.sh\n' "$S20CTL" "$S20CTL" > "$S20CTL/build/build.ninja"
# THE CONTROL MUST BE ON THE SAME DRIVE PATH AS THE SUBJECT: a tool that
# is not on the caller's PATH contributes nothing, and a drive that adds
# the libxslt bin only for the subject would read the control 0 for a
# reason that is not about the reader.
( cd "$S20CTL/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$XS/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv out.xml > "$D/s2dctl.json" 2>"$S20CTL/build/drive.err"
) || { echo "NO ANSWER: the cat control drive did not emit a derivation"; tail -3 "$S20CTL/build/drive.err"; exit 2; }
S_CTL_SCRIPT=$(carries "$D/s2dctl.json" 'spec-to-docbook\.sh')
S_CTL_XSLT_SRC=$(carries "$D/s2dctl.json" "$XS_NAME")
S_CTL_XSLT_PATH=$(python3 -c "
import json,sys
try: d=json.load(open('$D/s2dctl.json'))
except Exception: print(0); sys.exit()
print(int(any('$XS_NAME/bin' in p for v in d.values() for p in v['env'].get('PATH','').split(':'))))")

# ---- ARM 21: vapigen's `<library>.vapi`, an undeclared output -------------
# libayatana-appindicator 0.5.92's rule declares `AyatanaAppIndicator3-0.1.vala`
# as its output, but `vapigen --library=ayatana-appindicator3-0.1` writes
# `ayatana-appindicator3-0.1.vapi` beside it. The install step reads the `.vapi`
# undeclared, and real ninja checks neither name. Two halves of the fix:
# `vapigen_vapi` makes the `.vapi` an undeclared OUTPUT that rides the edge
# (`NIX_NINJA_OUTPUTS`), and `vapigen_unwritten_outputs` stamps the declared
# name vapigen never writes, so the command ends in `&& touch '<build>/
# AyatanaAppIndicator3-0.1.vala'` (`drv.args[0]`).
#
# THE TOOL IS A STUB. `vapigen_vapi` matches on the token whose file name is
# `vapigen`; the reader fires on any such token, store or not, and the stub
# keeps the fixture store-free. The stub is named `vapigen` beside the build
# root, the shape the real edge carries (`<vala>/bin/vapigen`). The command
# names it by absolute host path, which stays in `args[0]` byte for byte,
# so the `&& touch` suffix is greppable without depending on a store version.
# `drive` sets `NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0`, so the `.vapi` reaches
# the derivation only through the reader.
#
# THE FIXTURE'S VALUES ARE DERIVED FROM THE SUBJECT: the `.vapi` spelling
# `bindings/vala/ayatana-appindicator3-0.1.vapi` is what `vapigen_vapi`
# answers on this command; the arm asserts that spelling and nothing else.
# MUTATION CHECK: delete the `vapigen_vapi` call inside `undeclared_outputs`
# and `AV_VAPI_OUT` reads 0; delete the `let unwritten =` block in
# `build_task_derivation` and `AV_TOUCH` reads 0. The third half of the fix,
# the `.chain(vapigen_vapi(...))` in `new_task` that hands the `.vapi` to
# CONSUMERS through co-outputs, is not observable through a single-target
# `-t drv` drive, so this arm does not claim it.
S21=$D/vapigen2
mkdir -p "$S21/build/bindings/vala" "$S21/build/tools" "$S21/build/src"
printf '<repository/>\n' > "$S21/build/src/AyatanaAppIndicator3-0.1.gir"
printf '#!/bin/sh\n: > "$2"\n' > "$S21/build/tools/vapigen"; chmod +x "$S21/build/tools/vapigen"
# The real argv shape: `cd` into the dir the `.vapi` lands in, the tool
# named by an absolute host path (the stub stands in for the store tool
# the real edge names). The stub lives UNDER the build root: a stub beside
# it breaks program resolution, because the rewrite respells the program
# against the command's cd target while `which` resolves from the drive's
# cwd, and the two agree only under the build root. That mismatch is
# fixture-only (production runs the original command line), so the arm
# carries the layout that resolves.
printf 'rule vapi\n  command = cd %s/build/bindings/vala && %s/build/tools/vapigen --library=ayatana-appindicator3-0.1 --pkg gtk+-3.0 %s/build/src/AyatanaAppIndicator3-0.1.gir\nbuild bindings/vala/AyatanaAppIndicator3-0.1.vala: vapi %s/build/src/AyatanaAppIndicator3-0.1.gir\n' \
  "$S21" "$S21" "$S21" "$S21" > "$S21/build/build.ninja"
drive "$NN" "$TASK" "$S21/build" bindings/vala/AyatanaAppIndicator3-0.1.vala > "$D/vapigen2.json" \
  || { echo "NO ANSWER: the vapigen vapi drive did not emit a derivation"; tail -3 "$S21/build/drive.err"; exit 2; }
# ASSERT: NIX_NINJA_OUTPUTS carries the .vapi, and the emitted command line
# ends with the `&& touch` stamp for the declared name. The JSON the driver
# prints carries `args` as a string list, so the stamp is greppable over the
# JSON itself.
AV_VAPI_OUT=$(carries "$D/vapigen2.json" 'ayatana-appindicator3-0.1\.vapi')
AV_TOUCH=$(carries "$D/vapigen2.json" "touch '[^']*AyatanaAppIndicator3-0[.]1[.]vala'")
AV_VALA_OUT=$(carries "$D/vapigen2.json" 'AyatanaAppIndicator3-0\.1\.vala')
AV_GIR=$(carries "$D/vapigen2.json" 'AyatanaAppIndicator3-0.1\.gir')

# ---- ARM 21b: a file only the install script names ----------------------------
# KCMUtils' `kcmutils_generate_desktop_file` runs `kcmdesktopfilegenerator
# <json> <desktop>` from a custom target that declares no byproduct, and the
# install script names the file: kwin 6.8.4 compiled whole and its install died
# `cannot find ".../kcm_animations.desktop"` (B, 2026-12-23). The driver holds
# no rule for the tool: the one command naming a file the install copies is
# taken to write it, and must write it (NIX_NINJA_REQUIRED_OUTPUTS). A second
# file, named by two commands, must be claimed by neither. Commands do not run
# under -t drv, so the tool is a stub. MUTATION CHECK: delete the
# `note_installed_outputs` call in build.rs and KCM_OUT reads 0; drop the
# single-command condition in `undeclared_writers` and KCM_TWO reads nonzero.
# The phony of the file's own name is CMake's for a custom target named after
# its file (zstd's `zstd_manual.html`); it declares nothing.
S21K=$D/kcm
mkdir -p "$S21K/build/tools" "$S21K/build/src/kcms/a" "$S21K/src"
printf '{}\n' > "$S21K/src/kcm_a.json"
printf '#!/bin/sh\n: > "$2"\n' > "$S21K/build/tools/kcmdesktopfilegenerator"; chmod +x "$S21K/build/tools/kcmdesktopfilegenerator"
printf 'rule gen\n  command = cd %s/build/src/kcms/a && %s/build/tools/kcmdesktopfilegenerator %s/src/kcm_a.json %s/build/src/kcms/a/kcm_a.desktop %s/build/two.1\nbuild src/kcms/a/CMakeFiles/kcm_a-kcm-desktop-gen: gen %s/src/kcm_a.json\nrule link\n  command = %s/build/tools/kcmdesktopfilegenerator %s/build/two.1 b.1\nbuild CMakeFiles/link: link\nbuild src/kcms/a/kcm_a.desktop: phony src/kcms/a/CMakeFiles/kcm_a-kcm-desktop-gen\n' \
  "$S21K" "$S21K" "$S21K" "$S21K" "$S21K" "$S21K" "$S21K" "$S21K" > "$S21K/build/build.ninja"
printf 'include("%s/build/src/cmake_install.cmake")\n' "$S21K" > "$S21K/build/cmake_install.cmake"
printf 'file(INSTALL DESTINATION "${CMAKE_INSTALL_PREFIX}/share" TYPE FILE FILES "%s/build/src/kcms/a/kcm_a.desktop")\nfile(INSTALL DESTINATION "/x" TYPE FILE FILES\n  "%s/build/two.1")\n' \
  "$S21K" "$S21K" > "$S21K/build/src/cmake_install.cmake"
drive "$NN" "$TASK" "$S21K/build" src/kcms/a/CMakeFiles/kcm_a-kcm-desktop-gen > "$D/kcm.json" \
  || { echo "NO ANSWER: the KCM desktop file drive did not emit a derivation"; tail -3 "$S21K/build/drive.err"; exit 2; }
KCM_OUT=$(carries "$D/kcm.json" ':src/kcms/a/kcm_a\.desktop')
KCM_REQ=$(python3 -c "
import json,sys
d=json.load(open('$D/kcm.json'))
print(sum(v.get('env',{}).get('NIX_NINJA_REQUIRED_OUTPUTS','').count('kcm_a.desktop') for v in d.values()))")
KCM_TWO=$(carries_outputs "$D/kcm.json" 'two.1')
KCM_FLOOR=$(carries "$D/kcm.json" 'kcm_a-kcm-desktop-gen')

# ---- ARM 21c: KI18n's catalogs, undeclared on both sides -------------------
# `ki18n_install(po)` runs `cmake -DCOPY_TO=<tree> -DPO_DIR=<po> -P
# build-pofiles.cmake` from a custom target declaring neither directory. The
# task saw no catalog, wrote no translation and succeeded, and
# `install(DIRECTORY)` accepted the empty tree configure had made: the package
# built and shipped no translations (kwin 6.8.4, B, 2026-12-23). The `ts` twin
# with nothing to convert must NOT declare the tree, or an empty file stands
# in for it. MUTATION CHECK: delete `ki18n_tree` from `undeclared_outputs` and
# KI_OUT reads 0; delete the `ki18n_run` block in `new_task` and KI_IN reads 0.
S21I=$D/ki18n
mkdir -p "$S21I/build" "$S21I/po/fr"
printf 'msgid ""\nmsgstr ""\n' > "$S21I/po/fr/kcm_a.po"
: > "$S21I/build/build-pofiles.cmake"; : > "$S21I/build/build-tsfiles.cmake"
mkdir -p "$S21I/build/tools"
printf '#!/bin/sh\n' > "$S21I/build/tools/cmake"; chmod +x "$S21I/build/tools/cmake"
printf 'rule k\n  command = cd %s/build && %s -DCOPY_TO=%s/build/locale -DPO_DIR=%s/po -P %s/build/build-$kind.cmake\nbuild CMakeFiles/pofiles-0a: k\n  kind = pofiles\nbuild CMakeFiles/tsfiles-0a: k\n  kind = tsfiles\n' \
  "$S21I" "$S21I/build/tools/cmake" "$S21I" "$S21I" "$S21I" > "$S21I/build/build.ninja"
for k in po ts; do
  drive "$NN" "$TASK" "$S21I/build" CMakeFiles/${k}files-0a > "$D/ki18n-$k.json" \
    || { echo "NO ANSWER: the KI18n $k drive did not emit a derivation"; tail -3 "$S21I/build/drive.err"; exit 2; }
done
KI_OUT=$(carries_outputs "$D/ki18n-po.json" ':locale')
KI_IN=$(carries_inputs "$D/ki18n-po.json" 'kcm_a.po')
KI_TS=$(carries_outputs "$D/ki18n-ts.json" ':locale')
KI_FLOOR=$(carries "$D/ki18n-ts.json" 'tsfiles-0a')

# ---- ARM 22: the files a .qrc lists, and the climbs it traverses ------------
# MEASURED 2026-10-18 on qttools 6.11.2 (task
# `kjfa9zlgnrbn8nx0bbwk4nkmwq81ydzj-ninja-build.drv`): `rcc` died
# `Cannot find file '.../src/designer/src/designer/../../../shared/...'`
# although the normalized target was materialized - the kernel resolves each
# `..` against a directory that must EXIST, and `src/designer/src/designer`
# is declared by nothing. breeze-icons 6.30.0's pass 1 died the same way on
# entries no edge declares at all, and qtquick3d 6.11.2's on a generated
# `.qsbc` no scan can see. The tool is a stub; commands never run under
# -t drv. The fixture's geometry is production's: the qrc lives under the
# build dir, one entry climbs out through nonexistent intermediates to a
# source-tree file and one is plain relative to the command's cwd. A
# generated member is NOT in this fixture; it has its own twin below,
# because its wiring (defer, re-queue, bind) is a different claim from
# these spellings.
S22=$D/qrc; mkdir -p "$S22/build/icons" "$S22/build/.qt/rcc" "$S22/src/shared/img" "$S22/build/tools"
printf '#!/bin/sh\n: > "$2"\n' > "$S22/build/tools/rcc"; chmod +x "$S22/build/tools/rcc"
printf '<svg/>\n' > "$S22/src/shared/img/back.png"
printf 'data\n' > "$S22/build/icons/res.dat"
cat > "$S22/build/.qt/rcc/app.qrc" <<EOF
<RCC>
  <qresource prefix="/">
    <file alias="images/back.png">$S22/src/c/icons/sub/../../../shared/img/back.png</file>
    <file>res.dat</file>
  </qresource>
</RCC>
EOF
cat > "$S22/build/build.ninja" <<EOF
rule rcc
  command = cd $S22/build/icons && $S22/build/tools/rcc --output \$out --name app $S22/build/.qt/rcc/app.qrc
build icons/qrc_app.cpp: rcc .qt/rcc/app.qrc
EOF
drive "$NN" "$TASK" "$S22/build" icons/qrc_app.cpp > "$D/qrc.json" \
  || { echo "NO ANSWER: the qrc drive did not emit a derivation"; tail -3 "$S22/build/drive.err"; exit 2; }
Q_CLIMB=$(carries "$D/qrc.json" 'shared/img/back\.png')
Q_REL=$(carries "$D/qrc.json" 'icons/res\.dat')
Q_DIRS=$(carries "$D/qrc.json" 'src/c/icons/sub')
echo "qrc climb=$Q_CLIMB relative=$Q_REL climb-dirs=$Q_DIRS"
# THE NO-CLIMB CONTROL: a qrc whose entries stay under the build dir must
# add NO make-dirs, or every passing rcc task re-keys. Same drive, same
# command shape, plain entries only.
cat > "$S22/build/.qt/rcc/plain.qrc" <<EOF
<RCC>
  <qresource prefix="/">
    <file>res.dat</file>
  </qresource>
</RCC>
EOF
cat > "$S22/build/build2.ninja" <<EOF
rule rcc
  command = cd $S22/build/icons && $S22/build/tools/rcc --output \$out --name plain $S22/build/.qt/rcc/plain.qrc
build icons/qrc_plain.cpp: rcc .qt/rcc/plain.qrc
EOF
( cd "$S22/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -f build2.ninja -t drv icons/qrc_plain.cpp > "$D/qrc.ctl.json" 2>"$S22/build/drive.err"
) || { echo "NO ANSWER: the no-climb qrc drive did not emit a derivation"; tail -3 "$S22/build/drive.err"; exit 2; }
Q_CTL_DIRS=$(carries "$D/qrc.ctl.json" 'NIX_NINJA_MAKE_DIRS')
Q_CTL_RES=$(carries "$D/qrc.ctl.json" 'icons/res\.dat')
echo "qrc control make-dirs-key=$Q_CTL_DIRS relative=$Q_CTL_RES"

# ---- ARM 22b: an UNDECLARED generated member of an ON-DISK qrc DEFERS, ----
# re-queues, and BINDS
# MEASURED 2026-10-18 on qtquick3d 6.11.2: `res_particle_shaders.qrc`
# itself is generated, and the `.qsbc` it lists is too. SCOPE NOTE: this arm
# covers the ON-DISK half only (the fixture's `app.qrc` is hand-written, so
# the producing edge resolves late but the qrc reads at both resolutions).
# The entry is deliberately NON-CLIMBING (`gen.dat`, bound through the
# command-dir join): aaefd48's candidate join does no normalization, so a
# climbing entry could never bind there whatever the deferral did, and the
# control would not isolate the deferral. The climbing spelling is covered
# by the `a_climbing_entry` unit test. A generated qrc binds through the
# same deferral (arm 22d asserts the qrc-bind half), but its members stay
# unread until it exists on disk: `-t drv` does NOT carry them.
# Arm 22e builds that half.
# WHAT THIS ASSERTS: the undeclared-member drive EMITS a derivation carrying
# the member (`icons/gen.dat`), reached THROUGH DEFERRAL, while the same
# drive at aaefd48 emits WITHOUT it (the old silent drop: the reader is
# present there and the deferral is not). The defer line IS scored: for
# this drive deferral is the only route (the member's producer is
# undeclared, so it cannot resolve before the consumer and a direct bind
# is impossible). The declared twin carries at HEAD and at aaefd48 alike
# (the generic route is live where the subject runs). No pin drive: the
# pin's driver predates the tool handling this fixture needs and cannot
# run it at all (measured: `Failed to find ../tools/rcc`), so scoring a
# pin emission would read a tool gap as the class. The qrc-file-itself
# half binds the qrc the same way and carries no members this pass (arm
# 22d); both halves are asserted through the spelling the producer's edge
# outputs, never a store path or graph id.
S22B=$D/qrcdefer; mkdir -p "$S22B/build/icons" "$S22B/build/.qt/rcc" "$S22B/build/tools"
printf '#!/bin/sh\n: > "$2"\n' > "$S22B/build/tools/rcc"; chmod +x "$S22B/build/tools/rcc"
cat > "$S22B/build/.qt/rcc/app.qrc" <<EOF
<RCC>
  <qresource prefix="/">
    <file>gen.dat</file>
  </qresource>
</RCC>
EOF
cat > "$S22B/build/build.ninja" <<EOF
rule touch
  command = touch \$out
rule rcc
  command = cd $S22B/build/icons && $S22B/build/tools/rcc --output \$out --name app $S22B/build/.qt/rcc/app.qrc
build icons/gen.dat: touch
build icons/qrc_app.cpp: rcc .qt/rcc/app.qrc
EOF
( cd "$S22B/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv icons/qrc_app.cpp > "$D/qrcdefer.json" 2>"$S22B/build/drive.err"
) || { echo "NO ANSWER: the generated-member undeclared drive did not emit a derivation"; tail -3 "$S22B/build/drive.err"; exit 2; }
QB_DEFER=$(command grep -c 'deferred .* until the producer of' "$S22B/build/drive.err" 2>/dev/null || true)
QB_MISS=$(carries "$D/qrcdefer.json" 'icons/gen\.dat')
# Keep the HEAD drive's stderr: the pin and aaefd48 drives below reuse the
# same directory and its fixed drive.err name, overwriting it.
cp "$S22B/build/drive.err" "$D/qrcdefer.head.err"
# The twin where the producer is DECLARED: same geometry, the qrc names
# the member at a spelling the producing edge outputs, and the edge
# declares it as an input. This is the CONTROL: a declared input rides
# the generic route at every revision, so it must carry at HEAD, at the
# pin, and at aaefd48 alike. Its carriage is what makes silence on the
# undeclared half the defect rather than a broken fixture.
cat > "$S22B/build/build2.ninja" <<EOF
rule touch
  command = touch \$out
rule rcc
  command = cd $S22B/build/icons && $S22B/build/tools/rcc --output \$out --name app $S22B/build/.qt/rcc/plain.qrc
build icons/gen.dat: touch
build icons/qrc_plain.cpp: rcc .qt/rcc/plain.qrc icons/gen.dat
EOF
cat > "$S22B/build/.qt/rcc/plain.qrc" <<EOF
<RCC>
  <qresource prefix="/">
    <file>gen.dat</file>
  </qresource>
</RCC>
EOF
( cd "$S22B/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -f build2.ninja -t drv icons/qrc_plain.cpp > "$D/qrcdefer.bind.json" 2>"$S22B/build/drive2.err"
) || { echo "NO ANSWER: the generated-member bind drive did not emit a derivation"; tail -3 "$S22B/build/drive2.err"; exit 2; }
QB_BIND=$(carries "$D/qrcdefer.bind.json" 'icons/gen\.dat')
echo "qrc defer-line=$QB_DEFER undeclared-carry=$QB_MISS declared-carry=$QB_BIND"
# ---- ARM 22c: an edge's OWN qrc output is never its input ----------------
# `rcc -project -o gen.qrc` names the file it writes. Absent at scan time,
# so without the self-output guard the edge defers on itself and the
# scheduler refuses the cycle by name. WHAT THIS ASSERTS: the drive emits
# and refuses nothing. The refusal line is the reading: the driver goes on
# without the producer, so the drive's status alone would pass.
S22C=$D/qrcself; mkdir -p "$S22C/build"
cat > "$S22C/build/build.ninja" <<EOF
rule rcc
  command = cd $S22C/build && $S22B/build/tools/rcc -project -o gen.qrc
build gen.qrc: rcc
EOF
( cd "$S22C/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv gen.qrc > "$D/qrcself.json" 2>"$S22C/build/drive.err"
) || { echo "NO ANSWER: the self-output qrc drive did not emit a derivation"; tail -3 "$S22C/build/drive.err"; exit 2; }
if command grep -q 'deferral refused' "$S22C/build/drive.err"; then
  echo "FAIL: the edge deferred on its own qrc output - the self-output guard is gone"; exit 1
fi
QS_OUT=$(carries "$D/qrcself.json" 'NIX_NINJA_OUTPUTS')
QS_DEFER=$(command grep -c 'deferred .* until the producer of' "$S22C/build/drive.err" 2>/dev/null || true)
echo "qrc self-output outputs-key=$QS_OUT defer-line=$QS_DEFER"
# ---- ARM 22d: a GENERATED qrc binds through deferral (members stay open) --
# The qrc-file push half, unexercised until now: edge1 writes `app.qrc`
# (generated, absent at scan), edge2 consumes it over an absolute path.
# WHAT THIS ASSERTS: edge2's drive EMITS through deferral carrying the qrc
# itself (`app.qrc` in NIX_NINJA_INPUTS). The source member the qrc lists
# is NOT asserted: it joins the task at submission, which `-t drv` never
# reaches (arm 22e builds it). If the push is ever removed, edge2 emits
# without the qrc and QD_QRC scores it.
S22D=$D/qrcgen; mkdir -p "$S22D/build/icons" "$S22D/build/data"
printf 'data\n' > "$S22D/build/data/lib.dat"
cat > "$S22D/build/build.ninja" <<EOF
rule write
  command = printf '<RCC><qresource prefix="/"><file>../data/lib.dat</file></qresource></RCC>' > \$out
rule rcc
  command = cd $S22D/build/icons && $S22B/build/tools/rcc --output \$out --name app $S22D/build/.qt/rcc/app.qrc
build .qt/rcc/app.qrc: write
build icons/qrc_app.cpp: rcc
EOF
( cd "$S22D/build"
  PATH="$NN/bin:$TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
  NIX_NINJA_TASK="$TASK/bin/nix-ninja-task" \
  NIX_CONFIG="experimental-features = $FEAT" \
  NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
  "$NN/bin/nix-ninja" -t drv icons/qrc_app.cpp > "$D/qrcgen.json" 2>"$S22D/build/drive.err"
) || { echo "NO ANSWER: the generated-qrc drive did not emit a derivation"; tail -3 "$S22D/build/drive.err"; exit 2; }
QD_DEFER=$(command grep -c 'deferred .* until the producer of' "$S22D/build/drive.err" 2>/dev/null || true)
QD_QRC=$(carries_inputs "$D/qrcgen.json" 'app.qrc')
echo "qrc generated defer-line=$QD_DEFER qrc-carry=$QD_QRC"
# ---- ARM 22e: the members a GENERATED qrc lists reach its rcc run ----------
# breeze-icons 6.30.0: a script writes the qrc and rcc opens each file it
# lists. Nothing can read the list until the writing edge has run, so
# `add_produced_qrc_members` realises the qrc and adds them when the
# consumer's task is submitted, which `-t drv` never does: this arm BUILDS.
# The rcc here is a stand-in that copies the member and fails without it.
# WHAT THIS ASSERTS: the build passes with the member's text HERE, and at
# aaefd48, which binds the qrc but not its members, the rcc run fails on it.
S22E=$D/qrcmem
qrc_members() {  # DRV TASK DIR: build, the rcc output on stdout
  mkdir -p "$3/build/data" "$3/build/tools" "$3/build/.qt/rcc" "$3/build/icons"
  printf 'member text\n' > "$3/build/data/lib.dat"
  # shellcheck disable=SC2016 # expanded by the stand-in when it runs
  printf '#!/bin/sh\n(cd "$(dirname "$5")" && cat ../../data/lib.dat) > "$2"\n' > "$3/build/tools/rcc"
  chmod +x "$3/build/tools/rcc"
  cat > "$3/build/build.ninja" <<EOF
rule write
  command = printf '<RCC><qresource prefix="/"><file>../../data/lib.dat</file></qresource></RCC>' > \$out
rule rcc
  command = cd $3/build && $3/build/tools/rcc --output \$out --name app $3/build/.qt/rcc/app.qrc
build .qt/rcc/app.qrc: write
build icons/qrc_app.cpp: rcc .qt/rcc/app.qrc
EOF
  ( cd "$3/build" || exit 2
    PATH="$1/bin:$2/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
    NIX_NINJA_TASK="$2/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
    "$1/bin/nix-ninja" icons/qrc_app.cpp > "$3/build/drive.err" 2>&1 )
  QM_RC=$?
  cat "$3/build/icons/qrc_app.cpp" 2>/dev/null
}
QM_HERE=$(qrc_members "$NN" "$TASK" "$S22E/here"; exit "$QM_RC"); QM_HERE_RC=$?
QM_OLD=$(qrc_members "$AAE_DRV" "$AAE_TASK" "$S22E/old"; exit "$QM_RC"); QM_OLD_RC=$?
# The task's log says why; the driver names only its derivation.
QM_DRV=$(command grep -oE '/nix/store/[a-z0-9]{32}-ninja-build[^^ ]*[.]drv' "$S22E/old/build/drive.err" | head -n 1)
QM_WHY=$("$NIXP/bin/nix" log --extra-experimental-features "$FEAT" "$QM_DRV" 2>/dev/null | command grep -c 'data/lib.dat: No such file')
echo "qrc member build here=[$QM_HERE] rc=$QM_HERE_RC control=[$QM_OLD] rc=$QM_OLD_RC names-it=$QM_WHY"

# ---- ARM 27: a grd candidate produced late defers, not drops ---------------
# MEASURED 2026-10-20 on qtwebengine 6.11.2 (task
# `gs146m566pgnz6yhskfjp2qdwzh9q4fk-ninja-build.drv`): the grit edge's
# generated grd names `Images/3d-center.svg.compressed`, which a sibling
# compress edge produces and no edge declares. The candidate names the graph
# node, but the consumer resolves before the producer owns a derivation, so
# the old code dropped it in silence and grit died FileNotFoundError on the
# missing file. Same shape as the arm-22b qrc member: on-disk manifest (so
# the candidate reads at both resolutions), produced member absent at scan
# (so the existence half cannot bind it), undeclared producer (so a direct
# bind is impossible and deferral is the only route).
# WHAT THIS ASSERTS: the drive EMITS carrying `member.dat` THROUGH DEFERRAL
# (the defer line is scored), while the same drive at the pin and at aaefd48
# emits WITHOUT it (the candidate loop is present in both and the deferral
# in neither, so silence there isolates the deferral as the delta). No store
# tools: both fixtures are stub-only, so both controls can run them.
S27=$D/grddefer; mkdir -p "$S27/build"
cat > "$S27/build/app.grd" <<EOF
<grit><include file="member.dat" name="APP_MEMBER" type="BINDATA"/></grit>
EOF
cat > "$S27/build/build.ninja" <<EOF
rule touch
  command = touch \$out
rule consume
  command = cat \$in > \$out
build member.dat: touch
build out.txt: consume app.grd
EOF
drive "$NN" "$TASK" "$S27/build" out.txt > "$D/grddefer.json" 2>"$S27/build/drive.err" || {
  echo "NO ANSWER: the grd-defer drive did not emit a derivation"; tail -3 "$S27/build/drive.err"; exit 2; }
GD_DEFER=$(command grep -c 'deferred .* until the producer of' "$S27/build/drive.err" 2>/dev/null || true)
GD_MISS=$(carries_inputs "$D/grddefer.json" 'member.dat')
GD_DECL=$(carries_inputs "$D/grddefer.json" 'app.grd')
echo "grd defer-line=$GD_DEFER undeclared-carry=$GD_MISS declared=$GD_DECL"

# ---- ARM 23: the DIRECTORIES of a `cmake -E copy`, on a link edge ---------
# MEASURED 2026-10-18 on obs-studio 32.2.2 (task
# `97ahxhrwdn9izawi4gfyj6lnwdkndijbzw-ninja-build.drv`): the obs-browser link
# chains `cmake -E copy_if_different` and `cmake -E copy_directory` of its
# CEF siblings, and no edge declares them. The `copy_if_different` tail is
# verbatim from the round log; the `copy_directory` names the leaf's own
# missing `Resources/locales`. The declared input file is the floor.
# THE CEF TREE SITS IN A DASH-SIBLING ROOT, NOT UNDER $D, and that
# placement is the arm: the rewrite relativizes absolute paths through
# every ancestor with three or more components, so a tree under $D is
# respelled through their common parent and the generic relative branch
# carries it even without the reader - the pin control could never fail.
# Production's `/build/cef` beside `/build/source/build` shares only
# `/build` with the build dir, which is below the cutoff, so the absolutes
# survive there; a `$D-cef` dash-sibling shares only `/tmp`, which is
# below the cutoff the same way (the arm-19 helper rides the identical
# boundary). A `$D/cmkcopy-cef` slash child would NOT work: `$D/` is a
# prefix of it and the rewrite fires through the common parent.
S23=$D/cmkcopy; S23C=$D-cmkcopy-cef
mkdir -p "$S23/build/out" "$S23C/cef/Release" "$S23C/cef/Resources/locales"
printf 'lib\n' > "$S23C/cef/Release/libcef.so"
printf 'dat\n' > "$S23C/cef/Release/data.dat"
printf 'loc\n' > "$S23C/cef/Resources/locales/en.pak"
printf 'in\n' > "$S23/build/in.txt"
cat > "$S23/build/build.ninja" <<EOF
rule link
  command = cd $S23/build && $CMAKE_BIN -E copy_if_different $S23C/cef/Release/libcef.so $S23C/cef/Release/data.dat out/ && $CMAKE_BIN -E copy_directory $S23C/cef/Resources/locales out/res && $CMAKE_BIN -E touch out/stamp
build out/stamp: link in.txt
EOF
drive "$NN" "$TASK" "$S23/build" out/stamp > "$D/cmkcopy.json" \
  || { echo "NO ANSWER: the cmake-copy drive did not emit a derivation"; tail -3 "$S23/build/drive.err"; exit 2; }
K_LIB=$(carries_inputs "$D/cmkcopy.json" 'cef/Release/libcef.so')
K_DAT=$(carries_inputs "$D/cmkcopy.json" 'cef/Release/data.dat')
K_LOC=$(carries_inputs "$D/cmkcopy.json" 'Resources/locales/en.pak')
K_IN=$(carries "$D/cmkcopy.json" 'in\.txt')
echo "cmake-copy lib=$K_LIB data=$K_DAT locales=$K_LOC declared=$K_IN"

# ---- ARM 24: an ExternalProject configure's SOURCE_DIR ----------------------
# MEASURED 2026-10-18 on qtwebengine 6.11.2 (task
# `6q476jql51mcyw4r9w7mybmcbh6q130v-ninja-build.drv`): `cmake -S <src>/src/gn`
# died on the absent dir, whose only record is the stamp sibling
# `gn-source_dirinfo.txt` (`method=source_dir`: no download, no extract
# step). Command, stamp layout and info content mirror the failing edge.
# The URL-method twin is the second arm. CMake names the info file after
# the method (`${name}-${method}info.txt`, ExternalProject's
# shared_internal_commands.cmake in the pinned cmake 4.4.3), so a URL
# download writes `<name>-urlinfo.txt` and never a `source_dirinfo.txt`,
# and with SOURCE_DIR outside the build dir no extract step declares the
# tree (`external_project_extract_dirs` refuses an out-of-tree
# destination). The generic directory-argument reader is its only carrier,
# reached since 6e2ccd3 rebased the `-S` climb onto the leading `cd`. An
# earlier control wrote `method=download` into `source_dirinfo.txt`, a
# state CMake never creates, and demanded 0; it went red at 6e2ccd3 for
# exactly the rebase that made the real shape work.
S24=$D/epsrc; mkdir -p "$S24/build/dep-build" "$S24/build/dep-prefix/src/dep-stamp" "$S24/src/dep"
printf 'cmake_minimum_required(VERSION 3.20)\n' > "$S24/src/dep/CMakeLists.txt"
printf 'method=source_dir\nsource_dir=%s/src/dep\n' "$S24" > "$S24/build/dep-prefix/src/dep-stamp/dep-source_dirinfo.txt"
cat > "$S24/build/build.ninja" <<EOF
rule cfg
  command = cd $S24/build/dep-build && $CMAKE_BIN -GNinja -S $S24/src/dep -B $S24/build/dep-build && $CMAKE_BIN -E touch $S24/build/dep-prefix/src/dep-stamp/dep-configure
build dep-prefix/src/dep-stamp/dep-configure: cfg
EOF
drive "$NN" "$TASK" "$S24/build" dep-prefix/src/dep-stamp/dep-configure > "$D/epsrc.json" \
  || { echo "NO ANSWER: the source_dir drive did not emit a derivation"; tail -3 "$S24/build/drive.err"; exit 2; }
E_SRC=$(carries "$D/epsrc.json" 'src/dep/CMakeLists')
echo "ep-sourcedir tree=$E_SRC"
S24B=$D/epsrcdl; mkdir -p "$S24B/build/dep-build" "$S24B/build/dep-prefix/src/dep-stamp" "$S24B/src/dep"
printf 'cmake_minimum_required(VERSION 3.20)\n' > "$S24B/src/dep/CMakeLists.txt"
printf 'method=url\ncommand=\nsource_dir=%s/src/dep\nwork_dir=%s/build/dep-prefix/src\n' "$S24B" "$S24B" > "$S24B/build/dep-prefix/src/dep-stamp/dep-urlinfo.txt"
cat > "$S24B/build/build.ninja" <<EOF
rule cfg
  command = cd $S24B/build/dep-build && $CMAKE_BIN -GNinja -S $S24B/src/dep -B $S24B/build/dep-build && $CMAKE_BIN -E touch $S24B/build/dep-prefix/src/dep-stamp/dep-configure
build dep-prefix/src/dep-stamp/dep-configure: cfg
EOF
drive "$NN" "$TASK" "$S24B/build" dep-prefix/src/dep-stamp/dep-configure > "$D/epsrc.dl.json" \
  || { echo "NO ANSWER: the url-method drive did not emit a derivation"; tail -3 "$S24B/build/drive.err"; exit 2; }
E_DL=$(carries "$D/epsrc.dl.json" 'src/dep/CMakeLists')
echo "ep-sourcedir url-method tree=$E_DL (must be at least 1)"

# ---- ARM 25: the html tree a doxygen stamp edge writes ----------------------
# MEASURED 2026-10-18 on kdsoap-ws-discovery-client 0.4.0: `doxygen_add_docs
# (docs ... ALL USE_STAMP_FILE)` runs `cmake -E make_directory <out> &&
# doxygen <Doxyfile> && cmake -E touch docs.stamp`; the task ran rc=0, the
# stamp was stored, the html tree stayed in the sandbox as an undeclared
# write, and install died `file INSTALL cannot find <build>/docs/html`.
# Same undeclared-side-product family as the copy reader's openblas header.
# The tool is a stub; commands never run under -t drv. The stamp is the
# floor, the html tree the subject, the GENERATE_HTML=NO twin the control
# that the reader answers the config rather than the command.
S25=$D/doxyout; mkdir -p "$S25/build/docs" "$S25/build/tools" "$S25/src/docs"
printf '#!/bin/sh\nmkdir -p "$3"\n' > "$S25/build/tools/doxygen"; chmod +x "$S25/build/tools/doxygen"
cat > "$S25/build/docs/Doxyfile.docs" <<EOF
PROJECT_NAME           = kdsoap
OUTPUT_DIRECTORY       = $S25/build/docs
INPUT                  = $S25/src/docs
RECURSIVE              = YES
EOF
cat > "$S25/build/build.ninja" <<EOF
rule doxy
  command = cd $S25/src/docs && $CMAKE_BIN -E make_directory $S25/build/docs/html && $S25/build/tools/doxygen $S25/build/docs/Doxyfile.docs && $CMAKE_BIN -E touch $S25/build/docs/docs.stamp
build docs/docs.stamp: doxy
EOF
drive "$NN" "$TASK" "$S25/build" docs/docs.stamp > "$D/doxyout.json" \
  || { echo "NO ANSWER: the doxygen-output drive did not emit a derivation"; tail -3 "$S25/build/drive.err"; exit 2; }
O_STAMP=$(carries "$D/doxyout.json" 'docs/docs\.stamp')
O_HTML=$(carries_outputs "$D/doxyout.json" 'docs/html')
echo "doxygen-output stamp(floor)=$O_STAMP html=$O_HTML"
S25B=$D/doxyoutno; mkdir -p "$S25B/build/docs" "$S25B/build/tools" "$S25B/src/docs"
printf '#!/bin/sh\nmkdir -p "$3"\n' > "$S25B/build/tools/doxygen"; chmod +x "$S25B/build/tools/doxygen"
cat > "$S25B/build/docs/Doxyfile.docs" <<EOF
PROJECT_NAME           = kdsoap
OUTPUT_DIRECTORY       = $S25B/build/docs
GENERATE_HTML          = NO
INPUT                  = $S25B/src/docs
EOF
cat > "$S25B/build/build.ninja" <<EOF
rule doxy
  command = cd $S25B/src/docs && $CMAKE_BIN -E make_directory $S25B/build/docs/man && $S25B/build/tools/doxygen $S25B/build/docs/Doxyfile.docs && $CMAKE_BIN -E touch $S25B/build/docs/docs.stamp
build docs/docs.stamp: doxy
EOF
drive "$NN" "$TASK" "$S25B/build" docs/docs.stamp > "$D/doxyout.no.json" \
  || { echo "NO ANSWER: the html-off drive did not emit a derivation"; tail -3 "$S25B/build/drive.err"; exit 2; }
O_NOHTML=$(carries "$D/doxyout.no.json" 'docs/html')
echo "doxygen-output html-off control=$O_NOHTML (must be 0)"

# ---- ARM 28: the final .prl a Qt step2 edge writes, and its refusal --------
# Qt 6.12's `QtFinishPrlFile.cmake` writes `lib/libQt6<M>.prl` beside the
# declared step2 file and names it only as `-DFINAL_PRL_FILE_PATH=` on the
# command line; earlier releases named it in a `-DIN_META_FILE`. The pin
# reads only the meta-file spelling, so on this edge it emits the
# derivation without the `.prl` and qtbase's install fails a stage later.
# Two halves: the 6.12 edge must carry the `.prl` in NIX_NINJA_OUTPUTS, and
# an edge that runs the script with NEITHER spelling must be REFUSED
# (`undeclared_output_refusal` in `build_task_derivation`), never emitted.
# The argv is the unit test's, which is CMake's Ninja generator output for
# qtbase 6.12 corelib. MUTATION CHECK: delete the `-DFINAL_PRL_FILE_PATH=`
# lookup in `qt_final_prl_paths` and the 6.12 edge itself is refused, so the
# arm answers NO ANSWER at its first drive (caught, as no answer rather than
# FAIL); delete the `undeclared_output_refusal` call and PR_REFUSED reads 0.
S28=$D/qtprl; mkdir -p "$S28/build/src/corelib" "$S28/build/lib" "$S28/src/cmake"
printf '# stand-in\n' > "$S28/src/cmake/QtFinishPrlFile.cmake"
printf 'QMAKE_PRL_BUILD_DIR = x\n' > "$S28/build/src/corelib/preliminary_prl_for_Core_step1_Release.prl"
prl_ninja() {  # prl_ninja <build root> <extra -D args>
  cat <<EOF
rule prl
  command = cd $1/build/src/corelib && $CMAKE_BIN -DIN_FILE=$1/build/src/corelib/preliminary_prl_for_Core_step1_Release.prl -DOUT_FILE=$1/build/src/corelib/preliminary_prl_for_Core_step2_Release.prl $2 "-DLIBRARY_PREFIXES=lib;lib" "-DLIBRARY_SUFFIXES=.so;.a" -DLINK_LIBRARY_FLAG=-l -P $1/src/cmake/QtFinishPrlFile.cmake
build src/corelib/preliminary_prl_for_Core_step2_Release.prl: prl src/corelib/preliminary_prl_for_Core_step1_Release.prl
EOF
}
prl_ninja "$S28" "-DFINAL_PRL_FILE_PATH=$S28/build/lib/libQt6Core.prl" > "$S28/build/build.ninja"
drive "$NN" "$TASK" "$S28/build" src/corelib/preliminary_prl_for_Core_step2_Release.prl > "$D/qtprl.json" \
  || { echo "NO ANSWER: the Qt step2 drive did not emit a derivation"; tail -3 "$S28/build/drive.err"; exit 2; }
PR_STEP2=$(carries_outputs "$D/qtprl.json" 'preliminary_prl_for_Core_step2_Release.prl')
PR_OUT=$(carries_outputs "$D/qtprl.json" 'lib/libQt6Core.prl')
S28B=$D/qtprlno; mkdir -p "$S28B/build/src/corelib" "$S28B/src/cmake"
cp "$S28/src/cmake/QtFinishPrlFile.cmake" "$S28B/src/cmake/"
cp "$S28/build/src/corelib/preliminary_prl_for_Core_step1_Release.prl" "$S28B/build/src/corelib/"
prl_ninja "$S28B" "" > "$S28B/build/build.ninja"
if drive "$NN" "$TASK" "$S28B/build" src/corelib/preliminary_prl_for_Core_step2_Release.prl > "$D/qtprlno.json"; then
  PR_REFUSED=0
else
  # Refused by name, not failed for another reason.
  PR_REFUSED=$(command grep -c 'refused command:.*QtFinishPrlFile\|neither as -DFINAL_PRL_FILE_PATH=' "$S28B/build/drive.err" || true)
fi
echo "qtprl step2(floor)=$PR_STEP2 final-prl=$PR_OUT refused-without-path=$PR_REFUSED"

# ---- ARM 29: json_schema_compiler's registration bundle headers ---------
# MEASURED on qtwebengine 6.140 (task `q7xqxkl8...-ninja-build.drv`, single-
# target `knqpd3l2...`): the cpp-bundle-registration edge stats each
# namespace's implementation header under `--root` (`implemented_in`, else
# `<impl-dir>/<ns>/<ns>_api.h`) and none is declared, so the run raised on
# events' `declarative_api.h`; a missing DEFAULT header drops its include in
# silence. The fixture carries one of each. The tool is a stub: the drive
# parses argv, and the trigger is the `compiler.py` argument. The root is over
# DIR_UPLOAD_CAP with a python package, as chromium's is, so the dir-arg
# route cannot carry the headers at the pin (the ARM 26 lesson).
S29=$D/schemabundle; A29=$S29/chromium/extensions
mkdir -p "$S29/build/tools" "$S29/chromium/tools/json_schema_compiler" "$A29/common/api" \
  "$A29/browser/api/alarms" "$A29/browser/api/declarative" "$S29/chromium/pkg" "$S29/chromium/filler"
printf '#!/bin/sh\nexit 0\n' > "$S29/build/tools/python3"; chmod +x "$S29/build/tools/python3"
: > "$S29/chromium/tools/json_schema_compiler/compiler.py"
: > "$S29/chromium/pkg/__init__.py"
( cd "$S29/chromium/filler" && seq 1 1100 | xargs touch )
printf '[{"namespace": "alarms"}]\n' > "$A29/common/api/alarms.json"
printf '[{"namespace": "events", "compiler_options": {"implemented_in": "extensions/browser/api/declarative/declarative_api.h"}}]\n' \
  > "$A29/common/api/events.json"
: > "$A29/browser/api/alarms/alarms_api.h"
: > "$A29/browser/api/declarative/declarative_api.h"
cat > "$S29/build/build.ninja" <<EOF
rule schema
  command = $S29/build/tools/python3 ../chromium/tools/json_schema_compiler/compiler.py --root=../chromium/ --destdir=gen --namespace=extensions::api --generator=cpp-bundle-registration --impl-dir=extensions/browser/api ../chromium/extensions/common/api/alarms.json ../chromium/extensions/common/api/events.json
build gen/extensions/browser/api/generated_api_registration.cc: schema ../chromium/extensions/common/api/alarms.json ../chromium/extensions/common/api/events.json
EOF
SB_T=gen/extensions/browser/api/generated_api_registration.cc
drive "$NN" "$TASK" "$S29/build" "$SB_T" > "$D/schemabundle.json" || {
  echo "NO ANSWER: the schema bundle drive did not emit a derivation"; tail -3 "$S29/build/drive.err"; exit 2; }
SB_DECL=$(carries_inputs "$D/schemabundle.json" 'common/api/events.json')
SB_DEF=$(carries_inputs "$D/schemabundle.json" 'browser/api/alarms/alarms_api.h')
SB_IMPL=$(carries_inputs "$D/schemabundle.json" 'browser/api/declarative/declarative_api.h')
echo "schema bundle events.json(floor)=$SB_DECL default=$SB_DEF implemented_in=$SB_IMPL"

# ---- ARM 30: a directory argument, read from the directory the command runs in
# MEASURED on kdeclarative 6.30.0 (KDE round 2026-10-19, task jmvma7pp):
# qmlcachegen's `-I <build>/bin/` after `cd src/qmlcontrols/graphicaleffects`
# arrives as `../../../bin/`. Read against the build dir it climbed to the
# HOST's /bin, the task carried `/bin/sh` and deepened, and every source input
# landed one name too deep. Fixed in 6e2ccd3 (`source_dir_arg`). THE GEOMETRY
# IS THE POINT: the build dir sits three below $D, so the same spelling read
# against the build dir lands on $D/bin, a stand-in for the host's, which the
# pin carries. The positive half is a source dir the command names from its
# `cd` (dawn's --template-dir shape), absent when read against the build dir.
# THE PROGRAM IS A STORE PATH, as qmlcachegen is in production. A tool under
# the build dir named after the `cd` is a shape the control revision cannot
# resolve ("Failed to find ../../../tools/qmlcachegen"), so the pin emitted
# nothing and the arm could only answer NO ANSWER.
S30=$D/w/s; B30=$S30/build
QMLC=$(px 'writeShellScriptBin "qmlcachegen" "exit 0"')
[ -x "$QMLC/bin/qmlcachegen" ] || { echo "NO ANSWER: the qmlcachegen stand-in did not build"; exit 2; }
mkdir -p "$B30/bin" "$B30/src/qmlcontrols/graphicaleffects" "$S30/src/data" "$D/bin"
: > "$S30/src/data/floor.qml"; : > "$S30/src/data/sibling.js"
: > "$B30/bin/buildmark"; : > "$D/bin/hostmark"
cat > "$B30/build.ninja" <<EOF
rule qmlc
  command = cd $B30/src/qmlcontrols/graphicaleffects && $QMLC/bin/qmlcachegen -I ../../../bin/ --template-dir ../../../../src/data -o ../../../out.qmlc ../../../../src/data/floor.qml
build out.qmlc: qmlc ../src/data/floor.qml
EOF
drive "$NN" "$TASK" "$B30" out.qmlc > "$D/dirarg.json" || {
  echo "NO ANSWER: the directory argument drive did not emit a derivation"; tail -3 "$B30/drive.err"; exit 2; }
DA_DECL=$(carries_inputs "$D/dirarg.json" 'floor.qml')
DA_SRC=$(carries_inputs "$D/dirarg.json" 'sibling.js')
DA_HOST=$(carries_inputs "$D/dirarg.json" 'hostmark')
DA_BUILD=$(carries_inputs "$D/dirarg.json" 'buildmark')
echo "dir arg floor.qml(floor)=$DA_DECL source dir=$DA_SRC host stand-in=$DA_HOST build bin=$DA_BUILD"

# ---- ARM 31: the tree katehighlightingindexer writes, declared as an output
# MEASURED on syntax-highlighting 6.30.0 (KDE round 2026-10-19, task
# hkr2k8zp): `katehighlightingindexer <index> <xsd> <qrc> <dir>` writes the
# compressed syntax files into <dir>, the edge declares the index alone, and
# the rcc edge that depends on the index found none of them. Fixed in 6e2ccd3
# (`katehighlightingindexer_trees`). The index is the floor, the tree the
# subject. The tree is named `gen-syntax` (the package's is `syntax`) so the
# substring cannot match the index or the qrc.
S31=$D/kate; mkdir -p "$S31/build/tools" "$S31/src"
printf '#!/bin/sh\nexit 0\n' > "$S31/build/tools/katehighlightingindexer"
chmod +x "$S31/build/tools/katehighlightingindexer"
: > "$S31/src/language.xsd"; : > "$S31/build/syntax-data.qrc"
cat > "$S31/build/build.ninja" <<EOF
rule kate
  command = $S31/build/tools/katehighlightingindexer $S31/build/index.katesyntax $S31/src/language.xsd $S31/build/syntax-data.qrc $S31/build/gen-syntax
build index.katesyntax: kate ../src/language.xsd
EOF
drive "$NN" "$TASK" "$S31/build" index.katesyntax > "$D/kate.json" || {
  echo "NO ANSWER: the katehighlightingindexer drive did not emit a derivation"; tail -3 "$S31/build/drive.err"; exit 2; }
KT_IDX=$(carries_outputs "$D/kate.json" 'index.katesyntax')
KT_TREE=$(carries_outputs "$D/kate.json" 'gen-syntax')
echo "kate index(floor)=$KT_IDX tree=$KT_TREE"

# ---- ARM 39: doxygen's XML directory beside a declared index pair ---------
# MEASURED on wayland 1.25.0 (B, 2026-12-10): `xml-Client-doc` declares
# `index.xml` and `combine.xslt` while doxygen writes every per-struct XML
# beside them, and the combine edge's `xsltproc` read none of them; the -doc
# appendices came out empty. Fixed in 5a02e3d (`doxygen_xml_trees`). The pair
# is the floor and the directory the subject. The directory is a prefix of its
# own files, so the subject is the whole entry `:<dir>:`, never a substring.
S39=$D/doxyxml; mkdir -p "$S39/build/tools" "$S39/src"
printf '#!/bin/sh\nexit 0\n' > "$S39/build/tools/gen-doxygen.py"
chmod +x "$S39/build/tools/gen-doxygen.py"
: > "$S39/src/wayland.doxygen"
cat > "$S39/build/build.ninja" <<EOF
rule doxy
  command = $S39/build/tools/gen-doxygen.py --builddir=doc/xml/Client --section=Client --output-format=xml ../src/wayland.doxygen
build doc/xml/Client/combine.xslt doc/xml/Client/index.xml: doxy ../src/wayland.doxygen
EOF
drive "$NN" "$TASK" "$S39/build" doc/xml/Client/index.xml > "$D/doxyxml.json" || {
  echo "NO ANSWER: the doxygen XML drive did not emit a derivation"; tail -3 "$S39/build/drive.err"; exit 2; }
DX_IDX=$(carries_outputs "$D/doxyxml.json" ':doc/xml/Client/index.xml:')
DX_TREE=$(carries_outputs "$D/doxyxml.json" ':doc/xml/Client:')
echo "doxygen xml index(floor)=$DX_IDX tree=$DX_TREE"

# ---- ARM 40: a directory the command makes and archives into its tar -----
# MEASURED on zziplib 0.13.80 (B, 2026-12-10): the manpages.tar edge mkdirs
# man3, writes the pages into it and declares only the archive; install failed
# `file INSTALL cannot find .../docs/man3`. Fixed in d8cc76f
# (`tar_source_trees`). The argv is the package's shape, the leading `cd`
# included. The archive is the floor and the directory the subject.
S40=$D/tartree; mkdir -p "$S40/build/docs" "$S40/src"
: > "$S40/src/zziplib.xml"
cat > "$S40/build/build.ninja" <<EOF
rule mandoc
  command = cd $S40/build/docs && $BASH/bin/bash -c "test -d man3 && rm -rf man3; mkdir man3" && $BASH/bin/bash -c "tar cf manpages.tar man3"
build docs/manpages.tar: mandoc ../src/zziplib.xml
EOF
drive "$NN" "$TASK" "$S40/build" docs/manpages.tar > "$D/tartree.json" || {
  echo "NO ANSWER: the tar tree drive did not emit a derivation"; tail -3 "$S40/build/drive.err"; exit 2; }
TS_TAR=$(carries_outputs "$D/tartree.json" ':docs/manpages.tar:')
TS_TREE=$(carries_outputs "$D/tartree.json" ':docs/man3:')
echo "tar tree archive(floor)=$TS_TAR tree=$TS_TREE"

# ---- ARM 41: qtwebengine's gn ExternalProject carries its configure inputs, its
# composed source tree, and its install dir (commits 35bd0c8, 0115c2b). The
# fixture mirrors the gn shape: a source_dir stamp, a CMakeLists that takes the
# root through REALPATH and appends its cmake dir to CMAKE_MODULE_PATH, a
# src/3rdparty/gn tree it composes, and a tmp/gn-mkdirs.cmake naming the
# install dir. Three edges: configure, build, install. The root holding the
# build dir is the build step's negative. The conf and find module are the
# configure step's subjects; the composed tree is the build step's subject; the
# install dir is the install step's output subject.
QGNS=$D/qgnep; mkdir -p "$QGNS/build/src/gn" "$QGNS/build/src/gn/tmp" "$QGNS/build/src/gn/src/gn-stamp" "$QGNS/src/gn" "$QGNS/cmake" "$QGNS/src/3rdparty/gn" "$QGNS/src/gn/src"
printf 'cmake_minimum_required(VERSION 3.19)\n' > "$QGNS/src/gn/CMakeLists.txt"
cat >> "$QGNS/src/gn/CMakeLists.txt" <<'QGN_EOF'
if(NOT DEFINED WEBENGINE_ROOT_SOURCE_DIR)
  set(path_mode REALPATH)
  get_filename_component(WEBENGINE_ROOT_SOURCE_DIR "${CMAKE_CURRENT_LIST_DIR}/../.." ${path_mode})
endif()
include(${WEBENGINE_ROOT_SOURCE_DIR}/.cmake.conf)
set(GN_SOURCE_DIR ${WEBENGINE_ROOT_SOURCE_DIR}/src/3rdparty/gn)
set(CMAKE_MODULE_PATH ${CMAKE_MODULE_PATH} "${WEBENGINE_ROOT_SOURCE_DIR}/cmake")
find_package(Ninja 1.7.2 REQUIRED)
QGN_EOF
printf 'set(QT_REPO_MODULE_VERSION "6.11.2")\n' > "$QGNS/.cmake.conf"
printf 'include(FindPackageHandleStandardArgs)\n' > "$QGNS/cmake/FindNinja.cmake"
: > "$QGNS/src/3rdparty/gn/gen.py"
printf 'method=source_dir\nsource_dir=%s/src/gn\n' "$QGNS" > "$QGNS/build/src/gn/src/gn-stamp/gn-source_dirinfo.txt"
# The mkdirs script names the install dir as its second MAKE_DIRECTORY entry.
cat > "$QGNS/build/src/gn/tmp/gn-mkdirs.cmake" <<EOF
file(MAKE_DIRECTORY
  "$QGNS/build/src/gn"
  "$QGNS/build/install"
  "$QGNS/build/src/gn/tmp"
)
EOF
cat > "$QGNS/build/build.ninja" <<EOF
rule cfg
  command = cd $QGNS/build/src/gn && $CMAKE_BIN -GNinja -S $QGNS/src/gn -B $QGNS/build/src/gn && $CMAKE_BIN -E touch $QGNS/build/src/gn/src/gn-stamp/gn-configure
build src/gn/src/gn-stamp/gn-configure: cfg
rule bld
  command = cd $QGNS/build/src/gn && $CMAKE_BIN --build . && $CMAKE_BIN -E touch $QGNS/build/src/gn/src/gn-stamp/gn-build
build src/gn/src/gn-stamp/gn-build: bld src/gn/src/gn-stamp/gn-configure
rule ins
  command = cd $QGNS/build/src/gn && $CMAKE_BIN --build . --target install && $CMAKE_BIN -E touch $QGNS/build/src/gn/src/gn-stamp/gn-install
build src/gn/src/gn-stamp/gn-install: ins src/gn/src/gn-stamp/gn-build
EOF
drive "$NN" "$TASK" "$QGNS/build" src/gn/src/gn-stamp/gn-configure > "$D/qgnep.cfg.json" || {
  echo "NO ANSWER: the gn configure drive did not emit a derivation"; tail -3 "$QGNS/build/drive.err"; exit 2; }
QGN_CONF=$(carries_inputs "$D/qgnep.cfg.json" '.cmake.conf')
QGN_FIND=$(carries_inputs "$D/qgnep.cfg.json" 'cmake/FindNinja.cmake')
QGN_CMAKELISTS=$(carries_inputs "$D/qgnep.cfg.json" 'src/gn/CMakeLists.txt')
drive "$NN" "$TASK" "$QGNS/build" src/gn/src/gn-stamp/gn-build > "$D/qgnep.bld.json" || {
  echo "NO ANSWER: the gn build drive did not emit a derivation"; tail -3 "$QGNS/build/drive.err"; exit 2; }
QGN_COMPOSED=$(carries_inputs "$D/qgnep.bld.json" 'src/3rdparty/gn')
QGN_ROOT=$(input_entry "$D/qgnep.bld.json" '..')
# The negative's own floor: input_entry must find the build edge's declared
# stamp in the same JSON, or a 0 for the root is the instrument, not a reading.
QGN_ROOT_PROBE=$(input_entry "$D/qgnep.bld.json" 'src/gn/src/gn-stamp/gn-configure')
drive "$NN" "$TASK" "$QGNS/build" src/gn/src/gn-stamp/gn-install > "$D/qgnep.ins.json" || {
  echo "NO ANSWER: the gn install drive did not emit a derivation"; tail -3 "$QGNS/build/drive.err"; exit 2; }
QGN_INSTALL=$(carries_outputs "$D/qgnep.ins.json" ':install:')
QGN_INS_FLOOR=$(carries_outputs "$D/qgnep.ins.json" ':src/gn/src/gn-stamp/gn-install:')
echo "gn configure conf=$QGN_CONF find=$QGN_FIND lists(floor)=$QGN_CMAKELISTS; build composed=$QGN_COMPOSED root(negative)=$QGN_ROOT stamp(probe)=$QGN_ROOT_PROBE; install(floor)=$QGN_INS_FLOOR dir=$QGN_INSTALL"

# ---- ARM 42: TableGen's include closure, read from the seed to fixpoint ----
# MEASURED on llvm (37e658c): tblgen learns its includes from the depfile the
# run itself writes, so a fresh task held none and 3654 edges in one round died
# `could not find include file 'llvm/CodeGen/ValueTypes.td'`. The argv is the
# production shape (a_cd_prefixed_custom_command_is_still_recognised): CMake's
# leading `cd`, an absolute -I into a source tree beside the build dir, the
# absolute seed, `-o`/`-d`. The seed is the floor; ValueTypes.td (one include
# down) and SDNodeProperties.td (two down) are the subjects, so a reader that
# read one level only reads 1 of 2. A fake pass would need the control to
# carry them too, which the control reading refuses.
S42=$D/tblgen; mkdir -p "$S42/src/include/llvm/IR" "$S42/src/include/llvm/CodeGen" "$S42/build/lib/IR"
printf 'include "llvm/CodeGen/ValueTypes.td"\n' > "$S42/src/include/llvm/IR/Intrinsics.td"
printf 'include "llvm/CodeGen/SDNodeProperties.td"\n' > "$S42/src/include/llvm/CodeGen/ValueTypes.td"
printf 'class P;\n' > "$S42/src/include/llvm/CodeGen/SDNodeProperties.td"
TGB=$(px 'writeShellScriptBin "llvm-tblgen" "exit 0"')
[ -x "$TGB/bin/llvm-tblgen" ] || { echo "NO ANSWER: the llvm-tblgen stand-in did not build"; exit 2; }
cat > "$S42/build/build.ninja" <<EOF
rule tblgen
  command = cd $S42/build/lib/IR && $TGB/bin/llvm-tblgen -I$S42/src/include $S42/src/include/llvm/IR/Intrinsics.td -o IntrinsicImpl.inc -d IntrinsicImpl.inc.d
build lib/IR/IntrinsicImpl.inc: tblgen $S42/src/include/llvm/IR/Intrinsics.td
EOF
drive "$NN" "$TASK" "$S42/build" lib/IR/IntrinsicImpl.inc > "$D/tblgen.json" || {
  echo "NO ANSWER: the TableGen drive did not emit a derivation"; tail -3 "$S42/build/drive.err"; exit 2; }
TG_FLOOR=$(carries_inputs "$D/tblgen.json" 'llvm/IR/Intrinsics.td')
TG_SUBJ=$(carries_inputs "$D/tblgen.json" 'llvm/CodeGen/ValueTypes.td')
TG_SUBJ2=$(carries_inputs "$D/tblgen.json" 'llvm/CodeGen/SDNodeProperties.td')
echo "tablegen seed(floor)=$TG_FLOOR include=$TG_SUBJ include-of-include=$TG_SUBJ2"

# ---- ARM 43: the parts an XInclude run pulls into a document ---------------
# MEASURED on linux-pam (806b268): the doc build failed `failed to load
# external entity "../doc/adg/pam_start.xml"` with about twenty parts absent;
# an href names a part from INSIDE the document, resolved against the document
# that carries it. Keyed on --xinclude. The tool is a store-path stand-in,
# as arm 30's qmlcachegen is: the reader keys on the flag, and a bare name
# not on the gate's PATH aborts the emission. The named document is the
# floor; the part it
# includes (../man/pam_start.xml) and the part THAT includes (desc.xml, against
# man/, not adg/) are the subjects, so a reader resolving against one root, or
# one level only, misses the second. The reader spells a part against the
# document that names it (`doc/adg/../man/desc.xml`), so the subjects are read
# by input_entry, which normalizes, never as a substring.
S43=$D/xinclude; mkdir -p "$S43/build/doc/adg" "$S43/build/doc/man"
XSLT=$(px 'writeShellScriptBin "xsltproc" "exit 0"')
[ -x "$XSLT/bin/xsltproc" ] || { echo "NO ANSWER: the xsltproc stand-in did not build"; exit 2; }
printf '<book xmlns:xi="http://www.w3.org/2001/XInclude"><xi:include href="../man/pam_start.xml"/></book>\n' > "$S43/build/doc/adg/main.xml"
printf '<refentry xmlns:xi="http://www.w3.org/2001/XInclude"><xi:include href="desc.xml"/></refentry>\n' > "$S43/build/doc/man/pam_start.xml"
printf '<para/>\n' > "$S43/build/doc/man/desc.xml"
cat > "$S43/build/build.ninja" <<EOF
rule xinc
  command = $XSLT/bin/xsltproc --nonet --xinclude --stringparam generate.toc none -o doc/adg/out.html style.xsl doc/adg/main.xml
build doc/adg/out.html: xinc doc/adg/main.xml
EOF
drive "$NN" "$TASK" "$S43/build" doc/adg/out.html > "$D/xinclude.json" || {
  echo "NO ANSWER: the XInclude drive did not emit a derivation"; tail -3 "$S43/build/drive.err"; exit 2; }
XI_FLOOR=$(carries_inputs "$D/xinclude.json" 'doc/adg/main.xml')
XI_SUBJ=$(input_entry "$D/xinclude.json" 'doc/man/pam_start.xml')
XI_SUBJ2=$(input_entry "$D/xinclude.json" 'doc/man/desc.xml')
echo "xinclude document(floor)=$XI_FLOOR part=$XI_SUBJ part-of-part=$XI_SUBJ2"

# ---- ARM 44: the include directives of an rst document handed to a writer --
# MEASURED on rdma-core (afdfa7c): man pages built by rst2man pull option
# fragments through `.. include::` the edge does not declare, so every man
# page task failed with the fragment not found. Resolved against each
# including document's directory, transitively. The writer is a store-path
# stand-in, as arm 30's qmlcachegen is (the reader keys on an argument
# containing `rst2`). The document is the floor; common/opt_G.rst (included)
# and common/opt_inner.rst (included by it, against common/) are the
# subjects.
S44=$D/rst; mkdir -p "$S44/build/man/common"
RST=$(px 'writeShellScriptBin "rst2man" "exit 0"')
[ -x "$RST/bin/rst2man" ] || { echo "NO ANSWER: the rst2man stand-in did not build"; exit 2; }
printf 'Title\n=====\n\n.. include:: common/opt_G.rst\n' > "$S44/build/man/page.8.rst"
printf '.. include:: opt_inner.rst\n' > "$S44/build/man/common/opt_G.rst"
printf 'inner\n' > "$S44/build/man/common/opt_inner.rst"
cat > "$S44/build/build.ninja" <<EOF
rule rstman
  command = $RST/bin/rst2man man/page.8.rst man/page.8
build man/page.8: rstman man/page.8.rst
EOF
drive "$NN" "$TASK" "$S44/build" man/page.8 > "$D/rst.json" || {
  echo "NO ANSWER: the rst drive did not emit a derivation"; tail -3 "$S44/build/drive.err"; exit 2; }
RS_FLOOR=$(carries_inputs "$D/rst.json" 'man/page.8.rst')
RS_SUBJ=$(carries_inputs "$D/rst.json" 'man/common/opt_G.rst')
RS_SUBJ2=$(carries_inputs "$D/rst.json" 'man/common/opt_inner.rst')
echo "rst document(floor)=$RS_FLOOR include=$RS_SUBJ include-of-include=$RS_SUBJ2"

# ---- ARM 45: the files a gresource manifest lists ---------------------------
# MEASURED on glib's gio tests (143415f): the edge declares the manifest alone
# and the tool exited `Failed to locate 'test1.txt' in any source directory`.
# Files resolve against each --sourcedir and the manifest's own directory. The
# tool is a store-path stand-in, as arm 30's is (the reader keys on its
# basename). The manifest is the floor; test1.txt (beside the manifest) and
# test2.txt (only under --sourcedir) are the subjects, one per resolution
# route.
S45=$D/gresource; mkdir -p "$S45/build/gio/tests/res"
GCR=$(px 'writeShellScriptBin "glib-compile-resources" "exit 0"')
[ -x "$GCR/bin/glib-compile-resources" ] || { echo "NO ANSWER: the glib-compile-resources stand-in did not build"; exit 2; }
printf '<gresources><gresource prefix="/t"><file>test1.txt</file><file>test2.txt</file></gresource></gresources>\n' > "$S45/build/gio/tests/test.gresource.xml"
: > "$S45/build/gio/tests/test1.txt"
: > "$S45/build/gio/tests/res/test2.txt"
cat > "$S45/build/build.ninja" <<EOF
rule gr
  command = $GCR/bin/glib-compile-resources --target=gio/tests/test_resources.c --sourcedir=gio/tests/res --generate-source --c-name _g_test1 gio/tests/test.gresource.xml
build gio/tests/test_resources.c: gr gio/tests/test.gresource.xml
EOF
drive "$NN" "$TASK" "$S45/build" gio/tests/test_resources.c > "$D/gresource.json" || {
  echo "NO ANSWER: the gresource drive did not emit a derivation"; tail -3 "$S45/build/drive.err"; exit 2; }
GR_FLOOR=$(carries_inputs "$D/gresource.json" 'gio/tests/test.gresource.xml')
GR_SUBJ=$(carries_inputs "$D/gresource.json" 'gio/tests/test1.txt')
GR_SUBJ2=$(carries_inputs "$D/gresource.json" 'gio/tests/res/test2.txt')
echo "gresource manifest(floor)=$GR_FLOOR beside=$GR_SUBJ sourcedir=$GR_SUBJ2"

# ---- ARM 46: the package a `python -m` module names -----------------------
# MEASURED (24978af): sibling seeding keyed on `.py` command-line inputs, and
# `python -m a.b.c` names a module, so the generator reached the sandbox
# without its package and failed with the module not found. Roots are the
# PYTHONPATH assignments, then the working directory. The argv is the unit
# test's (a_dash_m_module_is_read_with_its_search_roots); the interpreter is a
# store-path stand-in, as arm 30's is. The declared data file is the floor;
# the module (src/gen/emit.py) and its sibling (src/gen/util.py, which only
# the seeded directory reaches) are the subjects.
S46=$D/pymod; mkdir -p "$S46/src/gen" "$S46/build"
PYS=$(px 'writeShellScriptBin "python3" "exit 0"')
[ -x "$PYS/bin/python3" ] || { echo "NO ANSWER: the python3 stand-in did not build"; exit 2; }
printf 'from gen import util\n' > "$S46/src/gen/emit.py"
printf 'x = 1\n' > "$S46/src/gen/util.py"
: > "$S46/src/gen/__init__.py"
: > "$S46/src/table.dat"
cat > "$S46/build/build.ninja" <<EOF
rule pymod
  command = env PYTHONPATH=../src $PYS/bin/python3 -m gen.emit ../src/table.dat gen.h
build gen.h: pymod ../src/table.dat
EOF
drive "$NN" "$TASK" "$S46/build" gen.h > "$D/pymod.json" || {
  echo "NO ANSWER: the python -m drive did not emit a derivation"; tail -3 "$S46/build/drive.err"; exit 2; }
PM_FLOOR=$(carries_inputs "$D/pymod.json" 'src/table.dat')
PM_SUBJ=$(carries_inputs "$D/pymod.json" 'src/gen/emit.py')
PM_SUBJ2=$(carries_inputs "$D/pymod.json" 'src/gen/util.py')
echo "python -m data(floor)=$PM_FLOOR module=$PM_SUBJ sibling=$PM_SUBJ2"

# ---- ARM 47: gtkdoc's doc dir and header dirs -----------------------------
# MEASURED on flatpak 1.18.4 (B, 2026-10-17): `meson --internal gtkdoc`
# copies the main file and the module's sections from <sourcedir>/<subdir>,
# and gtkdoc-scan reads each --headerdirs directory; no edge declares any of
# them and the gtkdoc edge died FileNotFoundError on
# doc/reference/libflatpak-docs.xml. Fixed in 16959d3
# (`gtkdoc_dirs_to_carry`). The argv is the meson internal gtkdoc shape the
# reader's unit tests pin, with the build dir INSIDE the source tree (meson's
# in-tree layout, the geometry `a_relative_gtkdoc_headerdir_resolves_...`
# asserts): the source root must be dropped as the build dir's ancestor and
# the doc dir and header dirs carried.
# Floor: the DECLARED decl file. Subjects: the header-dir file
# (flatpak-common.h) and the source doc dir's main file
# (libflatpak-docs.xml). A FAKE PASS would look like the whole-derivation
# grep matching the --mainfile ARG (it sits in the command line), which is
# why both subjects are scored with carries_inputs, reading
# NIX_NINJA_INPUTS only. The declared decl file shares the doc dir, so
# GK_MAIN's zero proves the reader did not merely carry the tree the edge
# names; flatpak-common.h is named by no token at all.
S47=$D/gtkdoc; mkdir -p "$S47/build" "$S47/doc/reference" "$S47/common"
MSN=$(px 'writeShellScriptBin "meson" "exit 0"')
[ -x "$MSN/bin/meson" ] || { echo "NO ANSWER: the meson stand-in did not build"; exit 2; }
: > "$S47/doc/reference/libflatpak-docs.xml"
: > "$S47/doc/reference/flatpak-decl.txt"
: > "$S47/common/flatpak-common.h"
cat > "$S47/build/build.ninja" <<EOF
rule gtkdoc
  command = $MSN/bin/meson --internal gtkdoc --sourcedir=$S47 --builddir=$S47/build --subdir=doc/reference --headerdirs=common --mainfile=libflatpak-docs.xml --modulename=flatpak --moduleversion= --mode=auto --cc=gcc --ld=gcc '--cflags=-I$S47/. -I$S47/build/common'
build doc/reference/docs.stamp: gtkdoc ../doc/reference/flatpak-decl.txt
EOF
drive "$NN" "$TASK" "$S47/build" doc/reference/docs.stamp > "$D/gtkdoc.json" || {
  echo "NO ANSWER: the gtkdoc drive did not emit a derivation"; tail -3 "$S47/build/drive.err"; exit 2; }
GK_DECL=$(carries_inputs "$D/gtkdoc.json" 'flatpak-decl.txt')
GK_HDR=$(carries_inputs "$D/gtkdoc.json" 'flatpak-common')
GK_MAIN=$(carries_inputs "$D/gtkdoc.json" 'libflatpak-docs.xml')
# The reports gtkdoc-mkdb always writes, which `gtkdoc-check` reads as a test
# (libnice 0.1.24, B, 2026-12-22: 42 of 43 tests passed, this one had no file).
GK_REP=0
for r in undocumented undeclared unused; do
  [ "$(carries_outputs "$D/gtkdoc.json" ":doc/reference/flatpak-$r.txt:")" -ge 1 ] && GK_REP=$((GK_REP+1))
done
echo "gtkdoc decl(floor)=$GK_DECL hdrdir=$GK_HDR docdir main=$GK_MAIN reports=$GK_REP"

# ---- ARM 49: valac resolves a --pkg against its --vapidir -----------------
# MEASURED on umockdev 0.19.3 (B, 2026-10-13): valac resolves a Vala package
# through --vapidir plus --pkg to a .vapi inside the package's own source
# tree. That file reaches no command line, so no edge declares it, the
# sandbox never stages it, and every task behind it in the desktop closure
# died with it. Fixed in b0e69e5 (`valac_referenced_paths`). The geometry is
# the reader's unit test's: build dir INSIDE the package tree, so the
# vapidir is the one-level climb `../src`.
# THE JOINED SPELLING IS DELIBERATE: the separated `--vapidir ../src` puts a
# bare climbing token on the command line, and HEAD's directory-argument arm
# (`source_dir_arg`, 6e2ccd3) would carry the whole vapidir and the subject
# with it - a pass that is not this reader's. The joined `--vapidir=../src`
# starts with `-`, so the generic arg loop skips it and only the valac
# reader sees the value; the reader's own trigger pins both spellings.
# The program is a store-path stand-in, as arm 30's qmlcachegen is: a stub
# under the build dir does not resolve at the control revision.
# Floor: the DECLARED .gir. Subject: the resolved libpcap.vapi, named by no
# token (the `--pkg libpcap` value cannot match inside NIX_NINJA_INPUTS,
# which is what carries_inputs reads). A FAKE PASS would be the generic
# arg loop carrying the vapidir - closed by the joined spelling above.
S49=$D/valac; mkdir -p "$S49/build" "$S49/src"
VLC=$(px 'writeShellScriptBin "valac" "exit 0"')
[ -x "$VLC/bin/valac" ] || { echo "NO ANSWER: the valac stand-in did not build"; exit 2; }
: > "$S49/src/umockdev.gir"
printf 'extern int x;\n' > "$S49/src/libpcap.vapi"
cat > "$S49/build/build.ninja" <<EOF
rule valac
  command = $VLC/bin/valac --vapidir=../src --pkg libpcap --pkg gio-2.0 ../src/umockdev.gir -o umockdev.c
build umockdev.c: valac ../src/umockdev.gir
EOF
drive "$NN" "$TASK" "$S49/build" umockdev.c > "$D/valac.json" || {
  echo "NO ANSWER: the valac drive did not emit a derivation"; tail -3 "$S49/build/drive.err"; exit 2; }
VL_DECL=$(carries_inputs "$D/valac.json" 'umockdev.gir')
VL_VAPI=$(carries_inputs "$D/valac.json" 'libpcap.vapi')
echo "valac gir(floor)=$VL_DECL vapi=$VL_VAPI"

# ---- ARM 56: valac's ABSOLUTE --vapidir under a `cd` INTO the build dir ---
# Arm 49's --vapidir is relative on its command line, and the ancestor
# rewrite turns an absolute --vapidir inside this gate's tree relative, so
# neither reaches the reader's absolute branch, which spelled its candidate from the
# build dir and lost it under a surviving `cd` (arm 52's class). Production
# reaches that branch with a SIBLING tree under the same top-level dir; here
# that is `$D-vapisib` beside `$D`. Under a deep TMPDIR the rewrite reaches the
# sibling too, so the argv is read first: a --vapidir that did not stay
# absolute is NO ANSWER, not a pass. The control is arm 52's (bc73280).
S56=$D/valin; mkdir -p "$S56/build/src" "$D-vapisib/vapi"
printf 'void main () {}\n' > "$S56/build/src/x.vala"
printf '// sibling vapi\n' > "$D-vapisib/vapi/sibvapi.vapi"
printf 'rule valac\n  command = cd %s/build/src && %s/bin/valac --vapidir %s-vapisib/vapi --pkg sibvapi x.vala -o x.c\nbuild src/x.c: valac src/x.vala\n' \
  "$S56" "$VLC" "$D" > "$S56/build/build.ninja"
drive "$NN" "$TASK" "$S56/build" src/x.c > "$D/valin.json" \
  || { echo "NO ANSWER: the sibling-vapidir valac drive did not emit a derivation"; tail -3 "$S56/build/drive.err"; exit 2; }
drive "$CWD_DRV" "$CWD_TASK" "$S56/build" src/x.c > "$D/valin.ctl.json" \
  || { echo "NO ANSWER: the sibling-vapidir valac drive at the control did not emit a derivation"; tail -3 "$S56/build/drive.err"; exit 2; }
VS_ABS=$(carries "$D/valin.json" "vapidir $D-vapisib/vapi")
VS_FLOOR=$(input_entry "$D/valin.json" src/x.vala)
VS_HERE=$(carries_inputs "$D/valin.json" 'sibvapi.vapi')
VS_CTL=$(carries_inputs "$D/valin.ctl.json" 'sibvapi.vapi')

# ---- ARM 50: kdwsdl2cpp's -import-path root rides whole -------------------
# MEASURED on kdsoap-ws-discovery-client 0.4.0 (B, 2026-10-18): kdwsdl2cpp
# maps each schema import URL to <import-path>/<host>/<path> and opens the
# file itself, so a generator edge declares only the .wsdl; the imported
# .xsd files reach no command line, the task logged ERROR, exited 0 and
# wrote an empty header. Fixed in 859af1c (`kdwsdl2cpp_import_dirs`). The
# argv and geometry are the reader's unit test's: root at <S>/wsdl BESIDE
# the build dir, `cd src` inside the build dir, the root spelled ABSOLUTE in
# the command (the rewrite turns it into the post-cd climb the generic
# directory arm, which asks the build dir without rebasing, cannot see).
# The program is a store-path stand-in, as arm 30's qmlcachegen is.
# Floor: the DECLARED .wsdl. Subject: the imported ws-discovery.xsd, named
# by no token. A FAKE PASS would look like the floor's prefix matching the
# subject pattern - the patterns anchor on the extension, and carries_inputs
# reads NIX_NINJA_INPUTS only, so the argv cannot satisfy either reading.
# NOTE: at HEAD the same root also qualifies for source_dir_arg (it rebases
# by the cd depth), so a mutation that deletes only this reader is not
# isolated by this arm alone; the pin control (37672a4, before both) still
# discriminates the class, which is what the gate scores.
S50=$D/kdwsdl; mkdir -p "$S50/build/src" \
  "$S50/wsdl/schemas.xmlsoap.org/ws/2005/04/discovery"
KDW=$(px 'writeShellScriptBin "kdwsdl2cpp-qt6" "exit 0"')
[ -x "$KDW/bin/kdwsdl2cpp-qt6" ] || { echo "NO ANSWER: the kdwsdl2cpp-qt6 stand-in did not build"; exit 2; }
: > "$S50/wsdl/schemas.xmlsoap.org/ws/2005/04/discovery/ws-discovery.wsdl"
: > "$S50/wsdl/schemas.xmlsoap.org/ws/2005/04/discovery/ws-discovery.xsd"
cat > "$S50/build/build.ninja" <<EOF
rule kdwsdl
  command = cd $S50/build/src && $KDW/bin/kdwsdl2cpp-qt6 -namespace WSDiscovery200504 -import-path $S50/wsdl -use-local-files-only $S50/wsdl/schemas.xmlsoap.org/ws/2005/04/discovery/ws-discovery.wsdl -o wsdl_ws-discovery.h
build src/wsdl_ws-discovery.h: kdwsdl ../wsdl/schemas.xmlsoap.org/ws/2005/04/discovery/ws-discovery.wsdl
EOF
drive "$NN" "$TASK" "$S50/build" src/wsdl_ws-discovery.h > "$D/kdwsdl.json" || {
  echo "NO ANSWER: the kdwsdl2cpp drive did not emit a derivation"; tail -3 "$S50/build/drive.err"; exit 2; }
KD_DECL=$(carries_inputs "$D/kdwsdl.json" 'ws-discovery.wsdl')
KD_XSD=$(carries_inputs "$D/kdwsdl.json" 'ws-discovery.xsd')
echo "kdwsdl wsdl(floor)=$KD_DECL xsd=$KD_XSD"

# ---- ARM 32: meinproc's `<srcdir>/customization`, and the store paths in it -
# MEASURED on kdoctools 6.30.0 (KDE round 2026-10-19): meinproc reads its
# catalogs under `--srcdir`, which configure writes and no edge declares
# (`Could not find kdoctools catalogs`, replica of lvf1k5zl), and configure
# writes docbook-xml's STORE PATH into the DTD there, which a task sandbox
# does not mount (`Entity 'kde' not defined`, task fhqk9vmh). Fixed in
# 6e2ccd3 (`meinproc_srcdir`, `store_paths_named_below`). The declared
# docbook is the floor; the catalog must ride the inputs and the store path
# the DTD names must ride `inputs.srcs`. The store path is the fixture's own
# (`nix store add`), so nothing else in the derivation can name it.
S32=$D/meinproc; B32=$S32/build
# A store-path program, as ARM 30's (the control cannot resolve a build-dir
# tool named after a cd).
MP6=$(px 'writeShellScriptBin "meinproc6" "exit 0"')
[ -x "$MP6/bin/meinproc6" ] || { echo "NO ANSWER: the meinproc6 stand-in did not build"; exit 2; }
mkdir -p "$B32/src/customization/dtd" "$B32/po/nl/docs" "$S32/dbx"
printf 'docbook-xml stand-in\n' > "$S32/dbx/docbookx.dtd"
MP_STORE=$(nix --extra-experimental-features "$FEAT" store add --name docbook-xml-standin "$S32/dbx")
[ -n "$MP_STORE" ] || { echo "NO ANSWER: nix store add produced no path for arm 32"; exit 2; }
printf '<catalog/>\n' > "$B32/src/customization/catalog.xml"
printf '<!ENTITY %% db SYSTEM "%s/docbookx.dtd">\n' "$MP_STORE" > "$B32/src/customization/dtd/kdedbx45.dtd"
: > "$B32/po/nl/docs/index.docbook"
cat > "$B32/build.ninja" <<EOF
rule meinproc
  command = cd $B32/po/nl/docs && $MP6/bin/meinproc6 --check --srcdir=$B32/src --cache index.cache.bz2 index.docbook
build po/nl/docs/index.cache.bz2: meinproc po/nl/docs/index.docbook
EOF
drive "$NN" "$TASK" "$B32" po/nl/docs/index.cache.bz2 > "$D/meinproc.json" || {
  echo "NO ANSWER: the meinproc drive did not emit a derivation"; tail -3 "$B32/drive.err"; exit 2; }
# srcs_has <json> <store path>: the path is in some derivation's inputs.srcs.
# BY BASENAME: this nix's derivation JSON lists srcs without the store dir
# (`0xcf...-docbook-xml-standin`), so a full-path match never held.
srcs_has() { python3 -c "
import json,os,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
want=os.path.basename('$2')
print(sum(want in [os.path.basename(s) for s in v.get('inputs',{}).get('srcs',[])] for v in d.values()))"; }
MP_DECL=$(carries_inputs "$D/meinproc.json" 'index.docbook')
MP_CAT=$(carries_inputs "$D/meinproc.json" 'customization/catalog.xml')
MP_SRC=$(srcs_has "$D/meinproc.json" "$MP_STORE")
echo "meinproc docbook(floor)=$MP_DECL catalog=$MP_CAT dtd store path in srcs=$MP_SRC"

# ---- ARM 33: protoc_wrapper.py's include roots are not data directories -
# MEASURED on qtwebengine (fixed in 6e2ccd3): `--proto-in-dir <dir>` and
# `--import-dir <dir>` are protoc include roots, and the directory argument
# arm took them as directories to carry whole, refusing third_party/perfetto/
# and the Chromium root over the upload cap. The exclusion is the
# `import_roots` argument of `source_dir_arg`, and its unit tests pass it by
# hand: replacing `&proto_roots` at the call site with `&[]` survived every
# test, so only a drive through the driver sees the wiring. A small root
# carries whole instead of refusing, so the sentinel beside the protos is the
# subject: carried means the root went down the directory arm. The import
# the reader resolves through the same root is the floor that the root is
# still read at all.
S33=$D/protowrap; B33=$S33/build
# A store-path interpreter, as the real edge's python3 is.
PY3=$(px 'writeShellScriptBin "python3" "exit 0"')
[ -x "$PY3/bin/python3" ] || { echo "NO ANSWER: the python3 stand-in did not build"; exit 2; }
mkdir -p "$B33" "$S33/tools" "$S33/src/protos"
: > "$S33/tools/protoc_wrapper.py"; : > "$B33/protoc"
printf 'syntax = "proto2";\nimport "protos/dep.proto";\n' > "$S33/src/protos/top.proto"
printf 'syntax = "proto2";\n' > "$S33/src/protos/dep.proto"
: > "$S33/src/rootmark.txt"
cat > "$B33/build.ninja" <<EOF
rule pw
  command = $PY3/bin/python3 ../tools/protoc_wrapper.py protos/top.proto --protoc ./protoc --proto-in-dir ../src/ --cpp-out-dir gen
build gen/protos/top.pb.h: pw ../src/protos/top.proto
EOF
drive "$NN" "$TASK" "$B33" gen/protos/top.pb.h > "$D/protowrap.json" || {
  echo "NO ANSWER: the protoc_wrapper drive did not emit a derivation"; tail -3 "$B33/drive.err"; exit 2; }
PW_DECL=$(carries_inputs "$D/protowrap.json" 'protos/top.proto')
PW_DEP=$(carries_inputs "$D/protowrap.json" 'protos/dep.proto')
PW_ROOT=$(carries_inputs "$D/protowrap.json" 'rootmark.txt')
echo "protoc_wrapper top.proto(floor)=$PW_DECL import=$PW_DEP root sentinel=$PW_ROOT"

# ---- ARM 38: the xkb tools that reopen a link by its resolved name -------
# MEASURED on xkeyboard-config 2.47 on configuration B (leaf `kg891f1w`): meson
# runs `rules/generate-options-symbols.py --xkb-config-root <source root>`,
# which reads the five section trees and `rules/*.part` that no edge declares,
# and the task died `AssertionError: Option ... does not resolve to any
# section`. The script reopens a section entry that is a link by
# `resolve().name`, as `python -m rules.generator` does, so a store link reads
# as a file named for its store path: both tasks must carry
# NIX_NINJA_COPY_INPUTS=1 for the task binary to place copies. Before the
# driver emitted that key the task binary matched the generator's command
# line itself, so the control revision sets it on neither edge. The argvs are
# the production ones; the drive only parses them. `rules/compat/vendors.lst`
# is a decoy for the options script, which never reads it.
S38=$D/xkbopt
mkdir -p "$S38/build/rules" "$S38/rules/generator" "$S38/rules/compat" "$S38/symbols/macintosh_vndr" "$S38/types"
: > "$S38/rules/generator/__init__.py"
printf '#!/bin/sh\nexit 0\n' > "$S38/rules/generate-options-symbols.py"; chmod +x "$S38/rules/generate-options-symbols.py"
printf '<xkbConfigRegistry/>\n' > "$S38/rules/base.xml"; cp "$S38/rules/base.xml" "$S38/rules/base.extras.xml"
printf '! model = keycodes\n' > "$S38/rules/0000-hdr.part"
: > "$S38/rules/rules.in"; : > "$S38/rules/compat/vendors.lst"
printf 'xkb_symbols "backspace" {};\n' > "$S38/symbols/capslock"
ln -s capslock "$S38/symbols/caps"
printf 'xkb_symbols "x" {};\n' > "$S38/symbols/macintosh_vndr/apple"
printf 'xkb_types "basic" {};\n' > "$S38/types/basic"
cat > "$S38/build/build.ninja" <<EOF
rule gos
  command = $MESON/bin/meson --internal exe --capture \$out -- $S38/rules/generate-options-symbols.py --rules-section=types --xkb-config-root $S38 ../rules/base.xml ../rules/base.extras.xml
rule gen
  command = env PYTHONPATH=$S38 $PY3/bin/python3 -m rules.generator rules --ruleset evdev --version v2 --output \$out --compat ../rules/rules.in
build rules/0440-option_types.part: gos ../rules/base.xml ../rules/base.extras.xml
build rules/evdev: gen ../rules/rules.in
EOF
drive "$NN" "$TASK" "$S38/build" rules/0440-option_types.part > "$D/xkbopt.json" || {
  echo "NO ANSWER: the options-script drive did not emit a derivation"; tail -3 "$S38/build/drive.err"; exit 2; }
drive "$NN" "$TASK" "$S38/build" rules/evdev > "$D/xkbgen.json" || {
  echo "NO ANSWER: the rules.generator drive did not emit a derivation"; tail -3 "$S38/build/drive.err"; exit 2; }
GO_DECL=$(carries_inputs "$D/xkbopt.json" 'rules/base.extras.xml')
GO_SYM=$(carries_inputs "$D/xkbopt.json" 'symbols/capslock')
GO_TYPES=$(carries_inputs "$D/xkbopt.json" 'types/basic')
GO_PART=$(carries_inputs "$D/xkbopt.json" 'rules/0000-hdr.part')
GO_DECOY=$(carries_inputs "$D/xkbopt.json" 'rules/compat/vendors.lst')
GO_COPY=$(env_is_one "$D/xkbopt.json" NIX_NINJA_COPY_INPUTS)
GG_DECL=$(carries_inputs "$D/xkbgen.json" 'rules/rules.in')
GG_COPY=$(env_is_one "$D/xkbgen.json" NIX_NINJA_COPY_INPUTS)
# The ROADMAP's closing reading for the class: an alias as link text, a
# regular file in a second section and a file in a `*_vndr` subdirectory, on
# both tools that reopen links by their resolved name.
GO_ALIAS=$(carries_aliases "$D/xkbopt.json" 'symbols/caps=capslock')
GO_VNDR=$(carries_inputs "$D/xkbopt.json" 'symbols/macintosh_vndr/apple')
GG_ALIAS=$(carries_aliases "$D/xkbgen.json" 'symbols/caps=capslock')
GG_VNDR=$(carries_inputs "$D/xkbgen.json" 'symbols/macintosh_vndr/apple')
GG_TYPES=$(carries_inputs "$D/xkbgen.json" 'types/basic')

# ---- ARM 34: the gcc toolchain wrapper an archive command names by bare name
# MEASURED on dtc (meson): the static library edge runs `gcc-ar`, which the
# cc wrapper does not ship (it lives in the unwrapped gcc the wrapper names in
# nix-support/orig-cc), and the task died `/bin/sh: gcc-ar: not found`,
# exit 127. Fixed in a343cbf (`gcc_toolchain_tools_named`, its call site in
# `build_task_derivation`). The predicate has unit tests; bypassing the call
# site survived every driver test, so only a drive sees the wiring. The
# subject is the orig-cc package in inputs.srcs AND its bin on the emitted
# PATH (either half lost fails at run time); the declared object is the floor.
S34=$D/gccar; mkdir -p "$S34/build/tests/libtrees.a.p"
: > "$S34/build/tests/libtrees.a.p/trees.S.o"
GA_ORIG=$(cat "$CC/nix-support/orig-cc" 2>/dev/null)
[ -x "${GA_ORIG:-/nonexistent}/bin/gcc-ar" ] || {
  echo "NO ANSWER: the gate's gcc wrapper names no orig-cc with a gcc-ar (${GA_ORIG:-none}), so arm 34 cannot model the class"; exit 2; }
cat > "$S34/build/build.ninja" <<'EOF'
rule STATIC_LINKER
  command = rm -f $out && gcc-ar csrDT $out $in
build tests/libtrees.a: STATIC_LINKER tests/libtrees.a.p/trees.S.o
EOF
drive "$NN" "$TASK" "$S34/build" tests/libtrees.a > "$D/gccar.json" || {
  echo "NO ANSWER: the gcc-ar drive did not emit a derivation"; tail -3 "$S34/build/drive.err"; exit 2; }
GA_DECL=$(carries_inputs "$D/gccar.json" 'trees.S.o')
GA_SRC=$(srcs_has "$D/gccar.json" "$GA_ORIG")
# path_has <json> <dir>: derivations whose emitted PATH holds DIR as a whole
# element. An input that never reaches PATH still fails at run time.
path_has() { python3 -c "
import json,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
print(sum('$2' in v.get('env',{}).get('PATH','').split(':') for v in d.values()))"; }
CP_PATH=$(path_has "$D/capnp.json" "$CAPNP/bin")
GA_PATH=$(path_has "$D/gccar.json" "$GA_ORIG/bin")
echo "gcc-ar trees.S.o(floor)=$GA_DECL orig-cc in srcs=$GA_SRC orig-cc bin on PATH=$GA_PATH"

# ---- THE PIN CONTROLS: the same fixtures against the pin's driver -------
if [ -x "$PIN_DRV/bin/nix-ninja" ] && [ -x "$PIN_TASK/bin/nix-ninja-task" ]; then
  drive "$PIN_DRV" "$PIN_TASK" "$S1/build" nvme_wrap.c > "$D/swig.pin.json" 2>/dev/null || true
  drive "$PIN_DRV" "$PIN_TASK" "$S26/build" gen/top_generated.h > "$D/flatc.pin.json" 2>/dev/null || true
  F_PIN=$(carries_inputs "$D/flatc.pin.json" 'common/inc.fbs')
  F_PIN_NESTED=$(carries_inputs "$D/flatc.pin.json" 'common/nested.fbs')
  [ -s "$D/flatc.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the flatc fixture, so its 0 is not a reading"; exit 2; }
  DRIVE_EXTRA_PATH="$CAPNP/bin" drive "$PIN_DRV" "$PIN_TASK" "$S80/build" lix/libstore/build/hook-instance.capnp.h > "$D/capnp.pin.json" 2>/dev/null || true
  [ -s "$D/capnp.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the capnp fixture, so its 0 is not a reading"; exit 2; }
  CP_PIN=$(input_entry "$D/capnp.pin.json" '../lix/libutil/logging.capnp')
  CP_PIN_NESTED=$(input_entry "$D/capnp.pin.json" '../lix/libutil/types.capnp')
  CP_PIN_PATH=$(path_has "$D/capnp.pin.json" "$CAPNP/bin")
  drive "$PIN_DRV" "$PIN_TASK" "$S81/build" lix/nix/nix.p/main.cc.o > "$D/pch.pin.json" 2>/dev/null || true
  [ -s "$D/pch.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the -include-pch fixture, so its 0 is not a reading"; exit 2; }
  PCH_PIN=$(input_entry "$D/pch.pin.json" '../lix/pch/precompiled-headers.hh')
  drive "$PIN_DRV" "$PIN_TASK" "$S36/build" gtk/theme/HighContrast/gtk-contained.css > "$D/sassc.pin.json" 2>/dev/null || true
  [ -s "$D/sassc.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the sassc fixture, so its 0 is not a reading"; exit 2; }
  SC_PIN=$(carries_inputs "$D/sassc.pin.json" 'HighContrast/_colors-hc.scss')
  SC_PIN_DRAW=$(carries_inputs "$D/sassc.pin.json" 'Adwaita/_drawing.scss')
  drive "$PIN_DRV" "$PIN_TASK" "$S37/build" rules/0141-ml1v1_s.part > "$D/xkbmv.pin.json" 2>/dev/null || true
  [ -s "$D/xkbmv.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the map-variants fixture, so its 0 is not a reading"; exit 2; }
  MV_PIN=$(carries_inputs "$D/xkbmv.pin.json" 'symbols/capslock')
  drive "$PIN_DRV" "$PIN_TASK" "$S38/build" rules/0440-option_types.part > "$D/xkbopt.pin.json" 2>/dev/null || true
  drive "$PIN_DRV" "$PIN_TASK" "$S38/build" rules/evdev > "$D/xkbgen.pin.json" 2>/dev/null || true
  [ -s "$D/xkbopt.pin.json" ] && [ -s "$D/xkbgen.pin.json" ] || {
    echo "NO ANSWER: the pin emitted no derivation for an xkb fixture edge, so its 0 is not a reading"; exit 2; }
  GO_PIN_SYM=$(carries_inputs "$D/xkbopt.pin.json" 'symbols/capslock')
  GO_PIN_COPY=$(env_is_one "$D/xkbopt.pin.json" NIX_NINJA_COPY_INPUTS)
  GG_PIN_COPY=$(env_is_one "$D/xkbgen.pin.json" NIX_NINJA_COPY_INPUTS)
  GG_PIN_ALIAS=$(carries_aliases "$D/xkbgen.pin.json" 'symbols/caps=capslock')
  drive "$PIN_DRV" "$PIN_TASK" "$S2/build" out.xml > "$D/its.pin.json" 2>/dev/null || true
  drive "$PIN_DRV" "$PIN_TASK" "$S3/build" upb/util/def_to_proto_test.upbdefs.h > "$D/proto.pin.json" 2>/dev/null || true
  drive "$PIN_DRV" "$PIN_TASK" "$S8/build" out.gir > "$D/girinc.pin.json" 2>/dev/null || true
  H_PIN=$(carries "$D/girinc.pin.json" 'thumb\.h')
  drive "$PIN_DRV" "$PIN_TASK" "$S51/source/build" Pos-0.1.gir > "$D/girpos.pin.json" 2>/dev/null || true
  [ -s "$D/girpos.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the positional gir fixture, so its 0 is not a reading"; exit 2; }
  GP_PIN=$(carries_inputs "$D/girpos.pin.json" 'posapp.c')
  drive "$PIN_DRV" "$PIN_TASK" "$S9/build" yadif.o > "$D/nasm.pin.json" 2>/dev/null || true
  N_PIN=$(carries "$D/nasm.pin.json" 'x86inc\.asm')
  drive "$PIN_DRV" "$PIN_TASK" "$S11/src/build" lib/pk.vapi > "$D/vapigen.pin.json" 2>/dev/null || true
  V_PIN=$(carries "$D/vapigen.pin.json" 'Pk-1\.0\.metadata')
  drive "$PIN_DRV" "$PIN_TASK" "$S12/build" qobject.o > "$D/mocinc.pin.json" 2>/dev/null || true
  M_PIN=$(carries "$D/mocinc.pin.json" 'moc_qobject\.cpp[^.]')
  drive "$PIN_DRV" "$PIN_TASK" "$S14/build" lib/A-1.0.typelib > "$D/girinc2.pin.json" 2>/dev/null || true
  T_PIN=$(carries "$D/girinc2.pin.json" 'lib/B-1\.0\.gir')
  drive "$PIN_DRV" "$PIN_TASK" "$S15/build" tests/t > "$D/pathdef.pin.json" 2>/dev/null || true
  D_PIN=$(carries "$D/pathdef.pin.json" 'testdata/scRGB-v2\.icc')
  drive "$PIN_DRV" "$PIN_TASK" "$S16/build" doc/X-doc > "$D/gidoc.pin.json" 2>/dev/null || true
  G_PIN=$(carries "$D/gidoc.pin.json" 'doc/logo\.svg')
  drive "$PIN_DRV" "$PIN_TASK" "$S17/build" doc/html > "$D/doxy.pin.json" 2>/dev/null || true
  X_PIN=$(carries "$D/doxy.pin.json" 'doc/misc/header\.html')
  drive "$PIN_DRV" "$PIN_TASK" "$S17W/build" html > "$D/doxywrap.pin.json" 2>/dev/null || true
  XW_PIN=$(carries_inputs "$D/doxywrap.pin.json" 'test/modifiers.c')
  drive "$PIN_DRV" "$PIN_TASK" "$S18/build" src/tls/certonly/P_autogen/timestamp > "$D/autogen.pin.json" 2>/dev/null || true
  A_PIN=$(carries "$D/autogen.pin.json" 'tls/shared/asn_p\.h')
  drive "$PIN_DRV" "$PIN_TASK" "$S18E/build" m/M_autogen/timestamp > "$D/autogen4.pin.json" 2>/dev/null || true
  E_PIN=$(carries_inputs "$D/autogen4.pin.json" 'lib/gen_i.h')
  # ARM 19's control: the pin's driver must NOT carry the composed module or
  # the vars file; the helper is the floor both sides carry.
  drive "$PIN_DRV" "$PIN_TASK" "$S19/build" opencv4.pc > "$D/cmkinc.pin.json" 2>/dev/null || true
  C_PIN_MODULE=$(carries "$D/cmkinc.pin.json" 'cmake/OpenCVUtils\.cmake')
  C_PIN_VARS=$(carries "$D/cmkinc.pin.json" 'vars/EnableModeVars\.cmake')
  # ARM 20's control: the pin's driver must NOT put xsltproc's bin on the
  # task's PATH, and the reader is absent there by construction. The
  # fixture puts the tool on the drive's PATH the way the subject does,
  # so the pin control is the reader's half, not the environment's.
  ( cd "$S20/build"
      PATH="$PIN_DRV/bin:$PIN_TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$CMAKE_BIN_DIR:$XS/bin" \
      NIX_NINJA_TASK="$PIN_TASK/bin/nix-ninja-task" \
      NIX_CONFIG="experimental-features = $FEAT" \
      NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
      "$PIN_DRV/bin/nix-ninja" -t drv out.xml > "$D/s2d.pin.json" 2>/dev/null
    ) || true
  S_XSLT_PIN=$(python3 -c "
import json,sys
try: d=json.load(open('$D/s2d.pin.json'))
except Exception: print(0); sys.exit()
print(int(any('$XS_NAME/bin' in p for v in d.values() for p in v['env'].get('PATH','').split(':'))))")
    ( cd "$S20CTL/build"
      PATH="$PIN_DRV/bin:$PIN_TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$CMAKE_BIN_DIR:$XS/bin" \
      NIX_NINJA_TASK="$PIN_TASK/bin/nix-ninja-task" \
      NIX_CONFIG="experimental-features = $FEAT" \
      NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
      "$PIN_DRV/bin/nix-ninja" -t drv out.xml > "$D/s2dctl.pin.json" 2>/dev/null
    ) || true
  S_CTL_XSLT_PIN=$(python3 -c "
import json,sys
try: d=json.load(open('$D/s2dctl.pin.json'))
except Exception: print(0); sys.exit()
print(int(any('$XS_NAME/bin' in p for v in d.values() for p in v['env'].get('PATH','').split(':'))))")
  # ARM 21's control: the pin's driver must NOT carry the `.vapi` in
  # NIX_NINJA_OUTPUTS, and must NOT stamp the declared name.
  drive "$PIN_DRV" "$PIN_TASK" "$S21/build" bindings/vala/AyatanaAppIndicator3-0.1.vala > "$D/vapigen2.pin.json" 2>/dev/null || true
  AV_PIN_OUTS=$(carries "$D/vapigen2.pin.json" 'ayatana-appindicator3-0.1\.vapi')
  AV_PIN_TOUCH=$(carries "$D/vapigen2.pin.json" "touch '[^']*AyatanaAppIndicator3-0[.]1[.]vala'")
  # ARM 22's control: the pin carries neither the climbed file nor the
  # relative one.
  drive "$PIN_DRV" "$PIN_TASK" "$S22/build" icons/qrc_app.cpp > "$D/qrc.pin.json" 2>/dev/null || true
  Q_PIN_CLIMB=$(carries "$D/qrc.pin.json" 'shared/img/back\.png')
  Q_PIN_REL=$(carries "$D/qrc.pin.json" 'icons/res\.dat')
  # ARM 27's pin control: the pin carries no produced grd member either.
  drive "$PIN_DRV" "$PIN_TASK" "$S27/build" out.txt > "$D/grddefer.pin.json" 2>/dev/null || true
  GD_PIN=$(carries_inputs "$D/grddefer.pin.json" 'member.dat')
  [ -s "$D/grddefer.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the grd-defer fixture, so its 0 is not a reading"; exit 2; }
  # ARM 22b's controls. The pin runs NO 22b drive: its driver predates the
  # tool handling this fixture needs (an absolute tool under a `cd`
  # prologue fails there with `Failed to find ../tools/rcc: cannot find
  # binary path`, measured, unrelated to qrc), so a pin drive can never
  # succeed-but-silent here and scoring it reads a tool gap as the class.
  # The defect model is HEAD vs aaefd48 instead: the reader is present in
  # both, the deferral only in HEAD.
  # Undeclared at aaefd48: emits WITHOUT the member (the reader is present
  # and the deferral is not, so silence here isolates the deferral as the
  # delta). Failed drive: NO ANSWER, never silence.
  drive "$AAE_DRV" "$AAE_TASK" "$S22B/build" icons/qrc_app.cpp > "$D/qrcdefer.aae.json" || { echo "NO ANSWER: the aaefd48 undeclared drive failed"; tail -3 "$S22B/build/drive.err"; exit 2; }
  QB_AAE_MISS=$(carries "$D/qrcdefer.aae.json" 'icons/gen\.dat')
  # Declared twin at aaefd48: must carry. The generic route is live where
  # the subject runs, which is what makes the undeclared half's silence
  # the defect rather than a broken fixture.
  ( cd "$S22B/build"
    PATH="$AAE_DRV/bin:$AAE_TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
    NIX_NINJA_TASK="$AAE_TASK/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
    "$AAE_DRV/bin/nix-ninja" -f build2.ninja -t drv icons/qrc_plain.cpp > "$D/qrcdefer.twinaae.json" 2>"$S22B/build/drive.err"
  ) || { echo "NO ANSWER: the aaefd48 declared-twin drive failed"; tail -3 "$S22B/build/drive.err"; exit 2; }
  QB_AAE_TWIN=$(carries "$D/qrcdefer.twinaae.json" 'icons/gen\.dat')
  # ARM 27's control: the candidate loop is present at aaefd48 and the
  # deferral is not, so the same drive emits WITHOUT the member there. A
  # failed drive is NO ANSWER, never silence.
  drive "$AAE_DRV" "$AAE_TASK" "$S27/build" out.txt > "$D/grddefer.aae.json" 2>/dev/null || {
    echo "NO ANSWER: the aaefd48 grd-defer drive failed"; tail -3 "$S27/build/drive.err"; exit 2; }
  GD_AAE=$(carries_inputs "$D/grddefer.aae.json" 'member.dat')
  [ -s "$D/grddefer.aae.json" ] || { echo "NO ANSWER: the aaefd48 grd-defer drive emitted nothing, so its 0 is not a reading"; exit 2; }
  # ARM 23's control: the pin carries the absolute FILES through the
  # generic absolute-file route but NOT the directory (an absolute DIR is
  # refused there by construction) - the directory is the reader's subject.
  drive "$PIN_DRV" "$PIN_TASK" "$S23/build" out/stamp > "$D/cmkcopy.pin.json" 2>/dev/null || true
  K_PIN_LIB=$(carries_inputs "$D/cmkcopy.pin.json" 'cef/Release/libcef.so')
  K_PIN_LOC=$(carries_inputs "$D/cmkcopy.pin.json" 'Resources/locales/en.pak')
  # ARM 24's control: the pin carries no source_dir tree.
  drive "$PIN_DRV" "$PIN_TASK" "$S24/build" dep-prefix/src/dep-stamp/dep-configure > "$D/epsrc.pin.json" 2>/dev/null || true
  E_PIN_SRC=$(carries "$D/epsrc.pin.json" 'src/dep/CMakeLists')
  # And no url-method tree: the pin predates 6e2ccd3's rebase, so the `-S`
  # climb resolved off the tree there and nothing carried it.
  drive "$PIN_DRV" "$PIN_TASK" "$S24B/build" dep-prefix/src/dep-stamp/dep-configure > "$D/epsrc.dl.pin.json" 2>/dev/null || true
  E_PIN_DL=$(carries "$D/epsrc.dl.pin.json" 'src/dep/CMakeLists')
  [ -s "$D/epsrc.dl.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the url-method twin, so its 0 is not a reading"; exit 2; }
  echo "ep-sourcedir url-method at the pin=$E_PIN_DL (must be 0)"
  # ARM 25's control: the pin carries the stamp but no html tree.
  drive "$PIN_DRV" "$PIN_TASK" "$S25/build" docs/docs.stamp > "$D/doxyout.pin.json" 2>/dev/null || true
  O_PIN_STAMP=$(carries "$D/doxyout.pin.json" 'docs/docs\.stamp')
  O_PIN_HTML=$(carries_outputs "$D/doxyout.pin.json" 'docs/html')
  # ARM 28's control: the pin emits the 6.12 edge WITHOUT the .prl, and
  # emits the no-path edge rather than refusing it. Each reading counts only
  # when its drive emitted: a pin drive that broke for another reason is no
  # answer, never the "does not carry" or "refuses" the arm wants.
  if drive "$PIN_DRV" "$PIN_TASK" "$S28/build" src/corelib/preliminary_prl_for_Core_step2_Release.prl > "$D/qtprl.pin.json" 2>/dev/null \
     && [ -s "$D/qtprl.pin.json" ]; then
    PR_PIN_OUT=$(carries_outputs "$D/qtprl.pin.json" 'lib/libQt6Core.prl')
  fi
  if drive "$PIN_DRV" "$PIN_TASK" "$S28B/build" src/corelib/preliminary_prl_for_Core_step2_Release.prl > "$D/qtprlno.pin.json" 2>/dev/null \
     && [ -s "$D/qtprlno.pin.json" ]; then
    PR_PIN_EMITS=1
  fi
  ( cd "$S10/build"
    PATH="$PIN_DRV/bin:$PIN_TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$CMAKE_BIN_DIR" \
    NIX_NINJA_TASK="$PIN_TASK/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
    "$PIN_DRV/bin/nix-ninja" -t drv lib/t > "$D/soname.pin.json" 2>/dev/null
  ) || true
  L_PIN=$(carries "$D/soname.pin.json" 'lib/libm\.so\.2[^.]')
  S_PIN=$(carries "$D/swig.pin.json" 'types\.h')
  I_PIN=$(carries "$D/its.pin.json" 'colord\.its')
  P_PIN=$(carries "$D/proto.pin.json" 'def_to_proto_public_import_test\.proto')
  # ARM 7's control: the pin's driver must NOT carry the compiler for the
  # same fixture, or the fixture does not model the class.
  ( cd "$S7/build"
    PATH="$PIN_DRV/bin:$PIN_TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin" \
    NIX_NINJA_TASK="$PIN_TASK/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
    "$PIN_DRV/bin/nix-ninja" -t drv out.gir > "$D/gircc.pin.json" 2>/dev/null
  ) || true
  G_CC_PIN=$(python3 -c "
import json
try: d=json.load(open('$D/gircc.pin.json'))
except Exception: print(0); sys.exit()
n=0
for v in d.values():
    ins=v.get('inputs',{})
    allins=' '.join(list(ins.get('srcs',[]))+list(ins.get('drvs',{}).keys()))
    onpath='gcc-wrapper' in v.get('env',{}).get('PATH','')
    if ('gcc-wrapper' in allins or 'gcc-16' in allins) and onpath: n+=1
print(n)")
  G_COPY_PIN=$(env_is_one "$D/gircc.pin.json" NIX_NINJA_COPY_INPUTS)
  # ARM 4's control: the same fixture against the pin's driver, same PATH and
  # XDG_DATA_DIRS. A pin that carries either arm means the fixture does not
  # model the class (or the control rev is not old enough).
  ( cd "$S4/build"
    PATH="$PIN_DRV/bin:$PIN_TASK/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$CMAKE_BIN_DIR" \
    XDG_DATA_DIRS="$NINJA_STORE/share" \
    NIX_NINJA_TASK="$PIN_TASK/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
    "$PIN_DRV/bin/nix-ninja" -t drv dep-prefix/src/dep-stamp/dep-configure > "$D/ep.pin.json" 2>/dev/null
  ) || true
  E_NINJA_PIN=$(python3 -c "
import json,sys
try: d=json.load(open('$D/ep.pin.json'))
except Exception: print(0); sys.exit()
print(int(any('ninja-1.13' in p for v in d.values() for p in v['env'].get('PATH','').split(':'))))")
  E_BINDIR_PIN=$(python3 -c "
import json,sys
try: d=json.load(open('$D/ep.pin.json'))
except Exception: print(0); sys.exit()
print(int(any(l.split(':')[1]=='deps/build/dep' for v in d.values() for l in v['env'].get('NIX_NINJA_OUTPUTS','').split(chr(10)) if l)))")
  # ARM 5's control: the SAME non-step regenerate fixture against the pin's
  # driver. The control rev (37672a4 default) long predates the reader, so it
  # declares nothing either - the CONTROL THAT MATTERS for this arm is not a
  # revision but `425778a`'s parent, which the gate cannot build by default.
  # So this arm asserts only the HEAD direction and says so rather than
  # claiming a control it does not have.
  drive "$PIN_DRV" "$PIN_TASK" "$S29/build" "$SB_T" > "$D/schemabundle.pin.json" 2>/dev/null || true
  [ -s "$D/schemabundle.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the schema bundle fixture, so its 0 is not a reading"; exit 2; }
  SB_PIN_DEF=$(carries_inputs "$D/schemabundle.pin.json" 'browser/api/alarms/alarms_api.h')
  SB_PIN_IMPL=$(carries_inputs "$D/schemabundle.pin.json" 'browser/api/declarative/declarative_api.h')
  drive "$PIN_DRV" "$PIN_TASK" "$B30" out.qmlc > "$D/dirarg.pin.json" 2>/dev/null || true
  [ -s "$D/dirarg.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the directory argument fixture, so its 0 is not a reading"; exit 2; }
  DA_PIN_SRC=$(carries_inputs "$D/dirarg.pin.json" 'sibling.js')
  DA_PIN_HOST=$(carries_inputs "$D/dirarg.pin.json" 'hostmark')
  drive "$PIN_DRV" "$PIN_TASK" "$S31/build" index.katesyntax > "$D/kate.pin.json" 2>/dev/null || true
  [ -s "$D/kate.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the katehighlightingindexer fixture, so its 0 is not a reading"; exit 2; }
  KT_PIN_TREE=$(carries_outputs "$D/kate.pin.json" 'gen-syntax')
  drive "$TRR_DRV" "$TRR_TASK" "$S39/build" doc/xml/Client/index.xml > "$D/doxyxml.pin.json" 2>/dev/null || true
  [ -s "$D/doxyxml.pin.json" ] || { echo "NO ANSWER: 5a02e3d^ emitted no derivation for the doxygen XML fixture, so its 0 is not a reading"; exit 2; }
  DX_PIN_TREE=$(carries_outputs "$D/doxyxml.pin.json" ':doc/xml/Client:')
  drive "$TRR_DRV" "$TRR_TASK" "$S40/build" docs/manpages.tar > "$D/tartree.pin.json" 2>/dev/null || true
  [ -s "$D/tartree.pin.json" ] || { echo "NO ANSWER: 5a02e3d^ emitted no derivation for the tar tree fixture, so its 0 is not a reading"; exit 2; }
  TS_PIN_TREE=$(carries_outputs "$D/tartree.pin.json" ':docs/man3:')
  # ARM 41's control: 35bd0c8^ must not carry the conf, find module, composed
  # tree, or install dir. A missing derivation is NO ANSWER, never a 0.
  drive "$QGN_DRV" "$QGN_TASK" "$QGNS/build" src/gn/src/gn-stamp/gn-configure > "$D/qgnep.cfg.ctl.json" 2>/dev/null || true
  [ -s "$D/qgnep.cfg.ctl.json" ] || { echo "NO ANSWER: 35bd0c8^ emitted no derivation for the gn configure fixture, so its 0 is not a reading"; exit 2; }
  QGN_CTL_CONF=$(carries_inputs "$D/qgnep.cfg.ctl.json" '.cmake.conf')
  QGN_CTL_FIND=$(carries_inputs "$D/qgnep.cfg.ctl.json" 'cmake/FindNinja.cmake')
  drive "$QGN_DRV" "$QGN_TASK" "$QGNS/build" src/gn/src/gn-stamp/gn-build > "$D/qgnep.bld.ctl.json" 2>/dev/null || true
  [ -s "$D/qgnep.bld.ctl.json" ] || { echo "NO ANSWER: 35bd0c8^ emitted no derivation for the gn build fixture, so its 0 is not a reading"; exit 2; }
  QGN_CTL_COMPOSED=$(carries_inputs "$D/qgnep.bld.ctl.json" 'src/3rdparty/gn')
  drive "$QGN_DRV" "$QGN_TASK" "$QGNS/build" src/gn/src/gn-stamp/gn-install > "$D/qgnep.ins.ctl.json" 2>/dev/null || true
  [ -s "$D/qgnep.ins.ctl.json" ] || { echo "NO ANSWER: 35bd0c8^ emitted no derivation for the gn install fixture, so its 0 is not a reading"; exit 2; }
  QGN_CTL_INSTALL=$(carries_outputs "$D/qgnep.ins.ctl.json" ':install:')
  # ARM 42's control: 37e658c^ must carry neither include.
  drive "$EAR_DRV" "$EAR_TASK" "$S42/build" lib/IR/IntrinsicImpl.inc > "$D/tblgen.ctl.json" 2>/dev/null || true
  [ -s "$D/tblgen.ctl.json" ] || { echo "NO ANSWER: 37e658c^ emitted no derivation for the TableGen fixture, so its 0 is not a reading"; exit 2; }
  TG_CTL=$(carries_inputs "$D/tblgen.ctl.json" 'llvm/CodeGen/ValueTypes.td')
  TG_CTL2=$(carries_inputs "$D/tblgen.ctl.json" 'llvm/CodeGen/SDNodeProperties.td')
  # ARM 43's control: 37e658c^ must carry neither part.
  drive "$EAR_DRV" "$EAR_TASK" "$S43/build" doc/adg/out.html > "$D/xinclude.ctl.json" 2>/dev/null || true
  [ -s "$D/xinclude.ctl.json" ] || { echo "NO ANSWER: 37e658c^ emitted no derivation for the XInclude fixture, so its 0 is not a reading"; exit 2; }
  XI_CTL=$(input_entry "$D/xinclude.ctl.json" 'doc/man/pam_start.xml')
  XI_CTL2=$(input_entry "$D/xinclude.ctl.json" 'doc/man/desc.xml')
  # ARM 44's control: 37e658c^ must carry neither fragment.
  drive "$EAR_DRV" "$EAR_TASK" "$S44/build" man/page.8 > "$D/rst.ctl.json" 2>/dev/null || true
  [ -s "$D/rst.ctl.json" ] || { echo "NO ANSWER: 37e658c^ emitted no derivation for the rst fixture, so its 0 is not a reading"; exit 2; }
  RS_CTL=$(carries_inputs "$D/rst.ctl.json" 'man/common/opt_G.rst')
  RS_CTL2=$(carries_inputs "$D/rst.ctl.json" 'man/common/opt_inner.rst')
  # ARM 45's control: 37e658c^ must carry neither listed file.
  drive "$EAR_DRV" "$EAR_TASK" "$S45/build" gio/tests/test_resources.c > "$D/gresource.ctl.json" 2>/dev/null || true
  [ -s "$D/gresource.ctl.json" ] || { echo "NO ANSWER: 37e658c^ emitted no derivation for the gresource fixture, so its 0 is not a reading"; exit 2; }
  GR_CTL=$(carries_inputs "$D/gresource.ctl.json" 'gio/tests/test1.txt')
  GR_CTL2=$(carries_inputs "$D/gresource.ctl.json" 'gio/tests/res/test2.txt')
  # ARM 46's control: 37e658c^ must carry neither the module nor its sibling.
  drive "$EAR_DRV" "$EAR_TASK" "$S46/build" gen.h > "$D/pymod.ctl.json" 2>/dev/null || true
  [ -s "$D/pymod.ctl.json" ] || { echo "NO ANSWER: 37e658c^ emitted no derivation for the python -m fixture, so its 0 is not a reading"; exit 2; }
  PM_CTL=$(carries_inputs "$D/pymod.ctl.json" 'src/gen/emit.py')
  PM_CTL2=$(carries_inputs "$D/pymod.ctl.json" 'src/gen/util.py')
  drive "$PIN_DRV" "$PIN_TASK" "$S47/build" doc/reference/docs.stamp > "$D/gtkdoc.pin.json" 2>/dev/null || true
  [ -s "$D/gtkdoc.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the gtkdoc fixture, so its 0 is not a reading"; exit 2; }
  GK_PIN_HDR=$(carries_inputs "$D/gtkdoc.pin.json" 'flatpak-common')
  GK_PIN_MAIN=$(carries_inputs "$D/gtkdoc.pin.json" 'libflatpak-docs.xml')
  drive "$PIN_DRV" "$PIN_TASK" "$S49/build" umockdev.c > "$D/valac.pin.json" 2>/dev/null || true
  [ -s "$D/valac.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the valac fixture, so its 0 is not a reading"; exit 2; }
  VL_PIN_VAPI=$(carries_inputs "$D/valac.pin.json" 'libpcap.vapi')
  drive "$PIN_DRV" "$PIN_TASK" "$S50/build" src/wsdl_ws-discovery.h > "$D/kdwsdl.pin.json" 2>/dev/null || true
  [ -s "$D/kdwsdl.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the kdwsdl2cpp fixture, so its 0 is not a reading"; exit 2; }
  KD_PIN_XSD=$(carries_inputs "$D/kdwsdl.pin.json" 'ws-discovery.xsd')
  drive "$PIN_DRV" "$PIN_TASK" "$B32" po/nl/docs/index.cache.bz2 > "$D/meinproc.pin.json" 2>/dev/null || true
  [ -s "$D/meinproc.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the meinproc fixture, so its 0 is not a reading"; exit 2; }
  MP_PIN_CAT=$(carries_inputs "$D/meinproc.pin.json" 'customization/catalog.xml')
  MP_PIN_SRC=$(srcs_has "$D/meinproc.pin.json" "$MP_STORE")
  drive "$PIN_DRV" "$PIN_TASK" "$B33" gen/protos/top.pb.h > "$D/protowrap.pin.json" 2>/dev/null || true
  [ -s "$D/protowrap.pin.json" ] || { echo "NO ANSWER: the pin emitted no derivation for the protoc_wrapper fixture, so its 0 is not a reading"; exit 2; }
  PW_PIN_ROOT=$(carries_inputs "$D/protowrap.pin.json" 'rootmark.txt')
  drive "$GAR_DRV" "$GAR_TASK" "$S34/build" tests/libtrees.a > "$D/gccar.pin.json" 2>/dev/null || true
  [ -s "$D/gccar.pin.json" ] || { echo "NO ANSWER: a343cbf^ emitted no derivation for the gcc-ar fixture, so its 0 is not a reading"; exit 2; }
  GA_PIN_SRC=$(srcs_has "$D/gccar.pin.json" "$GA_ORIG")
  GA_PIN_PATH=$(path_has "$D/gccar.pin.json" "$GA_ORIG/bin")
else
  echo "NO ANSWER: the pin's binaries are not resident, so the control cannot run"; exit 2
fi

echo "swig  types.h   here=$S_HERE  pin=$S_PIN   (edge declares nvme.i: $S_DECL refs)"
echo "its   colord.its here=$I_HERE  pin=$I_PIN"
echo "proto plain=$P_REG public=$P_PUB option=$P_OPT  pin=$P_PIN"
echo "ep    ninja-on-PATH=$E_NINJA bindir-declared=$E_BINDIR  pin: ninja=${E_NINJA_PIN:-?} bindir=${E_BINDIR_PIN:-?}"
echo "regen non-step edge declares a tree: $E_REGEN (must be 0)"
echo "vapigen metadata here=${V_MD:-?} pin=${V_PIN:-?}  (gir: ${V_GIR:-?})"
echo "soname libm.so.2 here=${L_SONAME:-?} pin=${L_PIN:-?} direct=${L_DIRECT:-?} (must be 0)  (real libm.so.2.17: ${L_REAL:-?}, direct ${L_DIRECT_REAL:-?})"
echo "nasm  x86inc.asm here=${N_INC:-?} pin=${N_PIN:-?}"
echo "girinc thumb.h here=${H_THUMB:-?} pin=${H_PIN:-?}  (listed bg.h: ${H_LISTED:-?})"
echo "girpos posapp.c here=${GP_C:-?} pin=${GP_PIN:-?}  (posapp.h here: ${GP_H:-?})"
echo "cwdin posin.c posin.h posinc.h mkin.h.template mkin.h  here=[$CWDIN_HERE] control($CWD_REV)=[$CWDIN_CTL]"
echo "protoin imp.proto here=${PI_HERE:-?} control=${PI_CTL:-?}  (top.proto here: ${PI_TOP:-?})"
echo "listin enums.c own.c lib.js here=[${LISTIN_HERE:-?}] control=[${LISTIN_CTL:-?}]"
echo "protostore descriptor.proto here=${PS_HERE:-?} control=${PS_CTL:-?}  (own.proto here: ${PS_OWN:-?})"
echo "valin sibvapi.vapi here=${VS_HERE:-?} control=${VS_CTL:-?}  (x.vala here: ${VS_FLOOR:-?}, absolute vapidir in argv: ${VS_ABS:-?})"
echo "mkenums template=$M_TMPL header=$M_HDR  (cd above the build dir)"
echo "cmkinc script=$C_SCRIPT helper=$C_HELPER module=$C_MODULE vars=$C_VARS  (pin: module=${C_PIN_MODULE:-?} vars=${C_PIN_VARS:-?})"
echo "s2d   script=$S_SCRIPT xslt-src=$S_XSLT_SRC xslt-path=$S_XSLT_PATH  (ctl: script=$S_CTL_SCRIPT xslt-src=$S_CTL_XSLT_SRC xslt-path=$S_CTL_XSLT_PATH; pin: xslt=${S_XSLT_PIN:-?} ctl=${S_CTL_XSLT_PIN:-?})"
echo "vapi  out=$AV_VAPI_OUT touch=$AV_TOUCH vala-out=$AV_VALA_OUT  (floor gir=$AV_GIR; pin: outs=${AV_PIN_OUTS:-?} touch=${AV_PIN_TOUCH:-?})"
echo "flatc include here=${F_HERE:-?} nested=${F_NESTED:-?} declared=${F_DECL:-?}  (pin include=${F_PIN:-?} nested=${F_PIN_NESTED:-?})"
echo "capnp import here=${CP_HERE:-?} nested=${CP_NESTED:-?} decoy=${CP_DECOY:-?} (must be 0) declared=${CP_DECL:-?} plugin on PATH=${CP_PATH:-?}  (pin import=${CP_PIN:-?} nested=${CP_PIN_NESTED:-?} plugin=${CP_PIN_PATH:-?})"
echo "pch   header here=${PCH_HDR:-?} its include=${PCH_DEEP:-?} no-flag control=${PCH_CTL:-?} (must be 0) declared=${PCH_DECL:-?}  (pin header=${PCH_PIN:-?})"
echo "xkb map-variants symbols file=${MV_FILE:-?} vendor=${MV_VNDR:-?} decoy=${MV_DECOY:-?} copy=${MV_COPY:-?} (both must be 0) declared=${MV_DECL:-?}  (pin file=${MV_PIN:-?})"
echo "xkb options symbols=${GO_SYM:-?} types=${GO_TYPES:-?} part=${GO_PART:-?} vndr=${GO_VNDR:-?} alias=${GO_ALIAS:-?} copy=${GO_COPY:-?} decoy=${GO_DECOY:-?} (must be 0) declared=${GO_DECL:-?}; generator types=${GG_TYPES:-?} vndr=${GG_VNDR:-?} alias=${GG_ALIAS:-?} copy=${GG_COPY:-?} declared=${GG_DECL:-?}  (pin symbols=${GO_PIN_SYM:-?} copy=${GO_PIN_COPY:-?} generator copy=${GG_PIN_COPY:-?} alias=${GG_PIN_ALIAS:-?})"
echo "sassc import colors-hc=${SC_HC:-?} drawing=${SC_DRAW:-?} nested=${SC_NESTED:-?} decoy=${SC_DECOY:-?} (must be 0) declared=${SC_DECL:-?}  (pin colors-hc=${SC_PIN:-?} drawing=${SC_PIN_DRAW:-?})"

# A DECLARED FILE MISSING HERE MEANS THE FIXTURE IS BROKEN, not that the reader
# is: the edge names it, so it must be carried whatever the reader does.
if [ "${S_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the swig fixture does not carry its OWN declared .i, so it is broken"; exit 2
fi
if [ "${M_TMPL:-0}" -lt 1 ] || [ "${M_HDR:-0}" -lt 1 ]; then
  echo "FAIL: a glib-mkenums name did not reach the emitted derivation (template=${M_TMPL:-?}, header=${M_HDR:-?}) - the cd above the build dir was dropped and the reader resolved against the wrong directory"
  exit 1
fi
if [ "$S_HERE" -lt 1 ] || [ "$I_HERE" -lt 1 ] || [ "${P_PUB:-0}" -lt 1 ] \
   || [ "${P_REG:-0}" -lt 1 ] || [ "${P_OPT:-0}" -lt 1 ] || [ "${F_HERE:-0}" -lt 1 ] \
   || [ "${F_NESTED:-0}" -lt 1 ] || [ "${GD_MISS:-0}" -lt 1 ]; then
  echo "FAIL: a reader's output did not reach the emitted derivation"
  exit 1
fi
if [ "$S_PIN" -ge 1 ] || [ "$I_PIN" -ge 1 ] || [ "${P_PIN:-0}" -ge 1 ] \
   || [ "${F_PIN:-0}" -ge 1 ] || [ "${F_PIN_NESTED:-0}" -ge 1 ] || [ "${GD_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries a target, so the fixture does not model the class"
  exit 1
fi
# ARM 26: the edge declares its own top schema whatever the reader does, so a
# zero there is a broken fixture rather than a reader finding.
if [ "${F_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the flatc fixture does not carry its OWN declared top.fbs, so it is broken"; exit 2
fi
# ARM 80: declared floor, both import levels here, the decoy nowhere, and
# neither import at the pin.
if [ "${CP_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the capnp fixture does not carry its OWN declared hook-instance.capnp, so it is broken"; exit 2
fi
if [ "${CP_HERE:-0}" -lt 1 ] || [ "${CP_NESTED:-0}" -lt 1 ]; then
  echo "FAIL: a capnp import did not reach the emitted derivation (import=${CP_HERE:-?}, nested=${CP_NESTED:-?})"
  exit 1
fi
if [ "${CP_DECOY:-0}" -ge 1 ]; then
  echo "FAIL: the capnp reader carried an absolute import resolved beside its importer, which capnp never opens"
  exit 1
fi
if [ "${CP_PATH:-0}" -lt 1 ]; then
  echo "FAIL: the capnp run's plugin package (capnproto) is not on the emitted PATH"
  exit 1
fi
if [ "${CP_PIN_PATH:-0}" -ge 1 ]; then
  echo "FAIL: the pin already puts capnproto on the emitted PATH, so the plugin reading does not model the class"
  exit 1
fi
if [ "${CP_PIN:-0}" -ge 1 ] || [ "${CP_PIN_NESTED:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries a capnp import, so the fixture does not model the class"
  exit 1
fi
# ARM 81: declared floor, the header and its include here, neither on the edge
# without -include-pch, and the header absent at the pin.
if [ "${PCH_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the -include-pch fixture does not carry its OWN declared main.cc, so it is broken"; exit 2
fi
if [ "${PCH_HDR:-0}" -lt 1 ] || [ "${PCH_DEEP:-0}" -lt 1 ]; then
  echo "FAIL: the header behind an -include-pch .pch did not reach the compile (header=${PCH_HDR:-?}, its include=${PCH_DEEP:-?})"
  exit 1
fi
if [ "${PCH_CTL:-0}" -ge 1 ]; then
  echo "FAIL: a compile without -include-pch carried the header behind a .pch it only depends on"
  exit 1
fi
if [ "${PCH_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the header behind the .pch, so the fixture does not model the class"
  exit 1
fi
# ARM 36: declared floor first, then the three imports here, the decoy nowhere,
# and the imports absent at the pin.
if [ "${SC_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the sassc fixture does not carry its OWN declared gtk-contained.scss, so it is broken"; exit 2
fi
if [ "${SC_HC:-0}" -lt 1 ] || [ "${SC_DRAW:-0}" -lt 1 ] || [ "${SC_NESTED:-0}" -lt 1 ]; then
  echo "FAIL: a sassc import did not reach the emitted derivation (colors-hc=${SC_HC:-?}, drawing=${SC_DRAW:-?}, nested=${SC_NESTED:-?})"
  exit 1
fi
if [ "${SC_DECOY:-0}" -ge 1 ]; then
  echo "FAIL: the sassc reader carried HighContrast/_colors.scss, which libsass never opens (a nested import resolved beside the wrong importer)"
  exit 1
fi
if [ "${SC_PIN:-0}" -ge 1 ] || [ "${SC_PIN_DRAW:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries a sassc import, so the fixture does not model the class"
  exit 1
fi
# ARM 37: declared floor first, then the symbols tree here (a vendor subdir
# included), the keycodes decoy nowhere, and the tree absent at the pin.
if [ "${MV_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the map-variants fixture does not carry its OWN declared mapping list, so it is broken"; exit 2
fi
if [ "${MV_FILE:-0}" -lt 1 ] || [ "${MV_VNDR:-0}" -lt 1 ]; then
  echo "FAIL: map-variants.py's symbols tree did not reach the emitted derivation (file=${MV_FILE:-?}, vendor=${MV_VNDR:-?})"
  exit 1
fi
if [ "${MV_DECOY:-0}" -ge 1 ]; then
  echo "FAIL: the map-variants reader carried keycodes/evdev, which the script never reads"
  exit 1
fi
if [ "${MV_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries map-variants.py's symbols tree, so the fixture does not model the class"
  exit 1
fi
if [ "${MV_COPY:-0}" -ge 1 ]; then
  echo "FAIL: the map-variants task asks for copies, though the script opens its data by the spelled name"
  exit 1
fi
# ARM 38: declared floors first; then the options script's sections and parts,
# the copy key on both edges, the decoy nowhere, and none of it at the pin.
if [ "${GO_DECL:-0}" -lt 1 ] || [ "${GG_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: an xkb fixture edge does not carry its OWN declared input, so it is broken"; exit 2
fi
if [ "${GO_SYM:-0}" -lt 1 ] || [ "${GO_TYPES:-0}" -lt 1 ] || [ "${GO_PART:-0}" -lt 1 ]; then
  echo "FAIL: generate-options-symbols.py's data did not reach the emitted derivation (symbols=${GO_SYM:-?} types=${GO_TYPES:-?} part=${GO_PART:-?})"
  exit 1
fi
if [ "${GO_VNDR:-0}" -lt 1 ] || [ "${GO_ALIAS:-0}" -lt 1 ] || [ "${GG_TYPES:-0}" -lt 1 ] || [ "${GG_VNDR:-0}" -lt 1 ] || [ "${GG_ALIAS:-0}" -lt 1 ]; then
  echo "FAIL: an xkb tool's vendor entry, second section or alias link text is missing (options vndr=${GO_VNDR:-?} alias=${GO_ALIAS:-?}; generator types=${GG_TYPES:-?} vndr=${GG_VNDR:-?} alias=${GG_ALIAS:-?})"
  exit 1
fi
if [ "${GO_COPY:-0}" -ne 1 ] || [ "${GG_COPY:-0}" -ne 1 ]; then
  echo "FAIL: an xkb tool that reopens links by their resolved name does not ask for copies (options=${GO_COPY:-?} generator=${GG_COPY:-?})"
  exit 1
fi
if [ "${GO_DECOY:-0}" -ge 1 ]; then
  echo "FAIL: the options reader carried rules/compat/vendors.lst, which the script never reads"
  exit 1
fi
if [ "${GO_PIN_SYM:-0}" -ge 1 ] || [ "${GO_PIN_COPY:-0}" -ge 1 ] || [ "${GG_PIN_COPY:-0}" -ge 1 ] || [ "${GG_PIN_ALIAS:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the options data or the copy key, so the fixture does not model the class"
  exit 1
fi
# ARM 27: the deferral is the only route, so the defer line is scored; and the
# declared manifest is the floor that makes the member's absence the defect.
if [ "${GD_DEFER:-0}" -lt 1 ]; then
  echo "FAIL: the grd candidate did not defer on its produced member - the deferral arm is gone and grit dies FileNotFoundError"
  exit 1
fi
if [ "${GD_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the grd-defer fixture does not carry its OWN declared app.grd, so it is broken"; exit 2
fi
if [ "${GD_AAE:-1}" -ge 1 ]; then
  echo "FAIL: aaefd48 already carries the produced grd member, so the fixture does not isolate the deferral"
  exit 1
fi
# ARM 4: both ExternalProject arms must fire here and NEITHER at the pin.
if [ "${E_NINJA:-0}" -lt 1 ] || [ "${E_BINDIR:-0}" -lt 1 ]; then
  echo "FAIL: an ExternalProject arm did not fire (ninja-on-PATH=${E_NINJA:-?}, bindir-declared=${E_BINDIR:-?})"
  exit 1
fi
if [ "${E_NINJA_PIN:-0}" -ge 1 ] || [ "${E_BINDIR_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries an ExternalProject arm, so the fixture does not model the class"
  exit 1
fi
# ARM 5: a non-step edge carrying cmake's regenerate pair must declare NO tree.
if [ "${E_REGEN:-1}" != 0 ]; then
  echo "FAIL: an ungated reader declared a tree on a NON-ExternalProject edge (got $E_REGEN, want 0) - this is the class that shipped broken twice"
  exit 1
fi
# ARM 7: the scanner's compiler must be carried HERE and NOT at the pin.
if [ "${G_CC:-0}" -lt 1 ]; then
  echo "FAIL: a g-ir-scanner edge did not carry the compiler it shells out to unnamed (got ${G_CC:-?}) - the task will die FileNotFoundError 'gcc'"
  exit 1
fi
if [ "${G_CC_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the compiler for the scanner fixture, so the fixture does not model the class"
  exit 1
fi
if [ "${G_COPY:-0}" -ne 1 ]; then
  echo "FAIL: a g-ir-scanner task does not place its inputs as copies (got ${G_COPY:-?}) - its .gir names each source by store path"
  exit 1
fi
if [ "${G_COPY_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already asks for copies on the scanner fixture, so the fixture does not model the class"
  exit 1
fi
# ARM 8: the listed header is the fixture's own floor; the included one is the
# subject, carried HERE and NOT at the pin.
if [ "${H_LISTED:-0}" -lt 1 ]; then
  echo "NO ANSWER: the gir filelist fixture does not carry its OWN listed header, so it is broken"; exit 2
fi
if [ "${H_THUMB:-0}" -lt 1 ]; then
  echo "FAIL: a header a scanned gir source includes did not reach the emitted derivation - the task will die No such file or directory"
  exit 1
fi
if [ "${H_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the gir header closure, so the fixture does not model the class"
  exit 1
fi
# ARM 51: both positional sources HERE, the .c NOT at the pin.
if [ "${GP_C:-0}" -lt 1 ] || [ "${GP_H:-0}" -lt 1 ]; then
  echo "FAIL: a source g-ir-scanner names positionally did not reach the emitted derivation (posapp.c=${GP_C:-0} posapp.h=${GP_H:-0}) - the scanner will die on the missing file"
  exit 1
fi
if [ "${GP_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the positional gir sources, so the fixture does not model the class"
  exit 1
fi
# ARM 52: all five entries HERE; the sources NOT at the control.
case "$CWDIN_HERE" in
  *[!0-9\ ]*|'') echo "NO ANSWER: the in-build-cd counts are not five numbers: [$CWDIN_HERE]"; exit 2 ;;
esac
[ "$(echo $CWDIN_HERE | wc -w)" -eq 5 ] || { echo "NO ANSWER: the in-build-cd counts are not five numbers: [$CWDIN_HERE]"; exit 2; }
for n in $CWDIN_HERE; do
  if [ "$n" -lt 1 ]; then
    echo "FAIL: under a cd into the build dir a bare-named input did not reach the emitted derivation (posin.c posin.h posinc.h mkin.h.template mkin.h = $CWDIN_HERE) - the candidate was rebased under the cd twice and dropped"
    exit 1
  fi
done
read -r CWC_C _ _ CWC_MT _ <<EOF
$CWDIN_CTL
EOF
if [ "${CWC_C:-0}" -ge 1 ] || [ "${CWC_MT:-0}" -ge 1 ]; then
  echo "FAIL: the control ($CWD_REV) already carries the in-build-cd inputs (posin.c=${CWC_C:-?} mkin.h.template=${CWC_MT:-?}), so the fixture does not model the class"
  exit 1
fi
# ARM 53: the declared proto is the fixture's floor; the import is the
# subject, carried HERE and NOT at the control.
if [ "${PI_TOP:-0}" -lt 1 ]; then
  echo "NO ANSWER: the in-build-cd protoc edge does not carry its own declared proto, so the fixture is broken"; exit 2
fi
if [ "${PI_HERE:-0}" -lt 1 ]; then
  echo "FAIL: under a cd into the build dir a protoc import did not reach the emitted derivation - the candidate was rebased under the cd twice and dropped"
  exit 1
fi
if [ "${PI_CTL:-0}" -ge 1 ]; then
  echo "FAIL: the control ($CWD_REV) already carries the in-build-cd protoc import, so the fixture does not model the class"
  exit 1
fi
# ARM 54: own.c is the floor; enums.c and lib.js are carried HERE and NOT at
# the control.
for v in "$LISTIN_HERE" "$LISTIN_CTL"; do
  case "$v" in
    *[!0-9\ ]*|'') echo "NO ANSWER: the in-build-cd filelist/node counts are not three numbers: [$v]"; exit 2 ;;
  esac
  [ "$(echo $v | wc -w)" -eq 3 ] || { echo "NO ANSWER: the in-build-cd filelist/node counts are not three numbers: [$v]"; exit 2; }
done
read -r LI_GEN LI_OWN LI_JS <<EOF
$LISTIN_HERE
EOF
read -r LIC_GEN _ LIC_JS <<EOF
$LISTIN_CTL
EOF
if [ "$LI_OWN" -lt 1 ]; then
  echo "NO ANSWER: the in-build-cd filelist edge does not carry its own relative entry, so the fixture is broken"; exit 2
fi
if [ "$LI_GEN" -lt 1 ] || [ "$LI_JS" -lt 1 ]; then
  echo "FAIL: under a cd into the build dir an absolute filelist entry or a node require did not reach the emitted derivation (enums.c=$LI_GEN lib.js=$LI_JS) - the candidate was rebased under the cd twice and dropped"
  exit 1
fi
if [ "$LIC_GEN" -ge 1 ] || [ "$LIC_JS" -ge 1 ]; then
  echo "FAIL: the control ($CWD_REV) already carries the in-build-cd filelist entry or node require (enums.c=$LIC_GEN lib.js=$LIC_JS), so the fixture does not model the class"
  exit 1
fi
# ARM 55: the in-tree import is the floor; the store import is NOT carried
# HERE and IS carried, as a climb, at the control.
if [ "${PS_OWN:-0}" -lt 1 ]; then
  echo "NO ANSWER: the store-import protoc edge does not carry its in-tree import, so the fixture is broken"; exit 2
fi
if [ "${PS_HERE:-0}" -ge 1 ]; then
  echo "FAIL: a protoc import resolved in the store reached NIX_NINJA_INPUTS ($PS_HERE entries) - it is carried as a climb out of the tree"
  exit 1
fi
if [ "${PS_CTL:-0}" -lt 1 ]; then
  echo "FAIL: the control ($CWD_REV) does not carry the store import either, so the fixture does not model the class"
  exit 1
fi
# ARM 56: the argv must keep the sibling --vapidir absolute (else the fixture
# never reached the branch); x.vala is the floor; the sibling .vapi is carried
# HERE and NOT at the control.
if [ "${VS_ABS:-0}" -lt 1 ]; then
  echo "NO ANSWER: the rewrite did not leave the sibling --vapidir absolute (a deep TMPDIR?), so arm 56 never reached valac's absolute branch"; exit 2
fi
if [ "${VS_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the sibling-vapidir valac edge does not carry its own x.vala, so the fixture is broken"; exit 2
fi
if [ "${VS_HERE:-0}" -lt 1 ]; then
  echo "FAIL: under a cd into the build dir a package valac resolves through an absolute --vapidir did not reach the emitted derivation - the candidate was rebased under the cd twice and dropped"
  exit 1
fi
if [ "${VS_CTL:-0}" -ge 1 ]; then
  echo "FAIL: the control ($CWD_REV) already carries the sibling vapi, so the fixture does not model the class"
  exit 1
fi
# ARM 9: the assembler include, HERE and NOT at the pin.
if [ "${N_INC:-0}" -lt 1 ]; then
  echo "FAIL: an assembler %include did not reach the emitted derivation - nasm will die unable to open include file"
  exit 1
fi
if [ "${N_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the assembler include, so the fixture does not model the class"
  exit 1
fi
# ARM 10: the real library is the floor; the soname link is the subject.
if [ "${L_REAL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the soname fixture does not carry its OWN library, so it is broken"; exit 2
fi
if [ "${L_SONAME:-0}" -lt 1 ]; then
  echo "FAIL: a soname link made by a sibling edge did not reach the link task - ld will not find the DT_NEEDED library"
  exit 1
fi
if [ "${L_DIRECT_REAL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the direct soname fixture does not carry its own library"; exit 2
fi
if [ "${L_DIRECT:-1}" != 0 ]; then
  echo "FAIL: a task handed the library directly gained its soname link (got $L_DIRECT) - every such banked link would re-key"
  exit 1
fi
if [ "${L_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the soname link, so the fixture does not model the class"
  exit 1
fi
# ARM 11: the gir is the floor; the metadata is the subject.
if [ "${V_GIR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the vapigen fixture does not carry its OWN gir, so it is broken"; exit 2
fi
if [ "${V_MD:-0}" -lt 1 ]; then
  echo "FAIL: vapigen's namespace metadata did not reach the emitted derivation - its renames never apply"
  exit 1
fi
if [ "${V_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the vapigen metadata, so the fixture does not model the class"
  exit 1
fi
# ARM 12: the json co-output is the floor (the phony route works at all); the
# included .cpp is the subject; the un-included sibling is the control.
if [ "${M_JSON:-0}" -lt 1 ]; then
  echo "NO ANSWER: the moc fixture does not carry the .json the phony names, so the phony route is broken"; exit 2
fi
if [ "${M_INC:-0}" -lt 1 ]; then
  echo "FAIL: the generated source the TU includes did not reach the emitted derivation (dropped as a compile artifact)"
  exit 1
fi
if [ "${M_OTHER:-0}" -ge 1 ]; then
  echo "FAIL: a generated source the TU does NOT include was carried, so the phony filter no longer holds"
  exit 1
fi
if [ "${M_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the included generated source, so the fixture does not model the class"
  exit 1
fi
# ARM 13: the msgfmt task carries the variable AND its store path; the swig
# task in the same environment carries neither.
if [ "${G_ENV:-0}" -lt 1 ] || [ "${G_SRC:-0}" -lt 1 ]; then
  echo "FAIL: GETTEXTDATADIRS (env=$G_ENV) or its store path (src=$G_SRC) did not reach the msgfmt task"
  exit 1
fi
if [ "${G_CTL:-0}" -ge 1 ]; then
  echo "FAIL: GETTEXTDATADIRS reached a task that does not run msgfmt, so the forward is not command-scoped"
  exit 1
fi
# ARM 14: the typelib's own gir is the floor; the included gir is the subject.
if [ "${T_A:-0}" -lt 1 ]; then
  echo "NO ANSWER: the typelib fixture does not carry its OWN gir, so it is broken"; exit 2
fi
if [ "${T_B:-0}" -lt 1 ]; then
  echo "FAIL: the gir included by meson's RELATIVE spelling did not reach the emitted derivation"
  exit 1
fi
if [ "${T_C:-0}" -lt 1 ]; then
  echo "FAIL: the gir included by an ABSOLUTE spelling did not reach the emitted derivation"
  exit 1
fi
if [ "${T_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the included gir, so the fixture does not model the class"
  exit 1
fi
# ARM 15: the link that runs the binary carries the directory; the compile
# that defines it does not; the pin carries nothing.
if [ "${D_LINK:-0}" -lt 1 ]; then
  echo "FAIL: the directory a define bakes into the binary did not reach the link task that runs it"
  exit 1
fi
if [ "${D_CTL:-0}" -ge 1 ]; then
  echo "FAIL: the compile edge that only DEFINES the path carried the directory, so the carry is not scoped to the runner"
  exit 1
fi
if [ "${D_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the defined directory, so the fixture does not model the class"
  exit 1
fi
# ARM 16: the declared page is the floor; the image and the urlmap are the
# subject; the pin carries neither.
if [ "${G_PAGE:-0}" -lt 1 ]; then
  echo "NO ANSWER: the gi-docgen fixture does not carry its DECLARED page, so it is broken"; exit 2
fi
if [ "${G_IMG:-0}" -lt 1 ] || [ "${G_MAP:-0}" -lt 1 ]; then
  echo "FAIL: a content file the gi-docgen TOML names did not reach the emitted derivation (image=$G_IMG urlmap=$G_MAP)"
  exit 1
fi
if [ "${G_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the TOML-named image, so the fixture does not model the class"
  exit 1
fi
# ARM 17: the Doxyfile is the floor; the header (file route) and a file under
# the INPUT directory (directory route) are the subject; the pin carries neither.
if [ "${X_CFG:-0}" -lt 1 ]; then
  echo "NO ANSWER: the doxygen fixture does not carry its DECLARED Doxyfile, so it is broken"; exit 2
fi
if [ "${X_HDR:-0}" -lt 1 ] || [ "${X_INC:-0}" -lt 1 ]; then
  echo "FAIL: a path the Doxyfile names did not reach the emitted derivation (header=$X_HDR include=$X_INC)"
  exit 1
fi
if [ "${X_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the Doxyfile's header, so the fixture does not model the class"
  exit 1
fi
if [ "${XW_CFG:-0}" -lt 1 ]; then
  echo "NO ANSWER: the wrapped doxygen fixture does not carry its DECLARED Doxyfile, so it is broken"; exit 2
fi
if [ "${XW_EX:-0}" -lt 1 ]; then
  echo "FAIL: a Doxyfile path resolved where a wrapper runs doxygen did not reach the emitted derivation (example=$XW_EX)"
  exit 1
fi
if [ "${XW_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the wrapped Doxyfile's example file, so the fixture does not model the class"
  exit 1
fi
# ARM 18: own.h (directory route) is the floor; the sibling HEADERS file is the
# subject; the pin carries the floor and not the subject.
if [ "${A_OWN:-0}" -lt 1 ]; then
  echo "NO ANSWER: the autogen fixture does not carry own.h by the MOC_INCLUDES route, so it is broken"; exit 2
fi
if [ "${A_SIB:-0}" -lt 1 ]; then
  echo "FAIL: a header the AutogenInfo.json HEADERS list names did not reach the emitted derivation"
  exit 1
fi
if [ "${A_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the sibling header, so the fixture does not model the class"
  exit 1
fi
if [ "${E_OWN:-0}" -lt 1 ]; then
  echo "NO ANSWER: the autogen include fixture does not carry m.h, so it is broken"; exit 2
fi
if [ "${E_GEN:-0}" -lt 1 ] || [ "${E_FAR:-0}" -lt 1 ] || [ "${E_NOT:-0}" -ge 1 ]; then
  echo "FAIL: an autogen edge does not carry just the headers its plan's files include (generated=$E_GEN far=$E_FAR unread=$E_NOT)"
  exit 1
fi
if [ "${E_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the included generated header, so the fixture does not model the class"
  exit 1
fi
# ARM 18b: cfg.h (the walk reached the dir) and the plan are the floor; the
# placed moc file and ParseCache.txt beneath the edge's own trees are the
# subject. The driver's own line that it dropped them is the control that the
# fixture models the class.
if [ "${B_CFG:-0}" -lt 1 ] || [ "${B_PLAN:-0}" -lt 1 ]; then
  echo "FAIL: the second-pass autogen task lost its configure file or its plan (cfg=$B_CFG plan=$B_PLAN)"
  exit 1
fi
if [ "${B_MOC:-0}" -ge 1 ] || [ "${B_CACHE:-0}" -ge 1 ]; then
  echo "FAIL: an autogen edge carries its own earlier output as an input (moc=$B_MOC cache=$B_CACHE) - moc will die EACCES writing it"
  exit 1
fi
if [ "${B_DROP:-0}" -lt 1 ]; then
  echo "NO ANSWER: the driver found no earlier output beneath the autogen trees, so the fixture does not model the class"; exit 2
fi
# ARM 19: the script and the helper are the floor; the module (composed
# from the helper's `set`) and the vars file (`CMAKE_CURRENT_LIST_DIR`,
# third level) are the subjects, carried HERE and NOT at the pin.
if [ "${C_SCRIPT:-0}" -lt 1 ]; then
  echo "NO ANSWER: the cmake -P fixture does not carry its OWN script, so it is broken"; exit 2
fi
if [ "${C_HELPER:-0}" -lt 1 ]; then
  echo "NO ANSWER: the cmake -P fixture does not carry its declared helper, so it is broken"; exit 2
fi
if [ "${C_MODULE:-0}" -lt 1 ] || [ "${C_VARS:-0}" -lt 1 ]; then
  echo "FAIL: a composed cmake include did not reach the emitted derivation (module=$C_MODULE vars=$C_VARS) - the task will die 'include could not find requested file'"
  exit 1
fi
if [ "${C_PIN_MODULE:-0}" -ge 1 ] || [ "${C_PIN_VARS:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the composed cmake include, so the fixture does not model the class"
  exit 1
fi
# ARM 20: the script itself is the floor; xsltproc must be carried HERE
# (input closure AND emitted PATH), and the cat control must carry the
# script but NOT xsltproc; the pin carries xsltproc nowhere.
if [ "${S_SCRIPT:-0}" -lt 1 ]; then
  echo "NO ANSWER: the shell-script fixture does not carry its OWN script, so it is broken"; exit 2
fi
if [ "${S_XSLT_SRC:-0}" -lt 1 ] || [ "${S_XSLT_PATH:-0}" -lt 1 ]; then
  echo "FAIL: a tool a shell script runs did not reach the emitted derivation (src=$S_XSLT_SRC path=$S_XSLT_PATH) - the task will die '<tool>: not found' and exit 0"
  exit 1
fi
if [ "${S_CTL_SCRIPT:-0}" -lt 1 ]; then
  echo "NO ANSWER: the cat control fixture does not carry the script, so it is broken"; exit 2
fi
if [ "${S_CTL_XSLT_SRC:-0}" -ge 1 ] || [ "${S_CTL_XSLT_PATH:-0}" -ge 1 ]; then
  echo "FAIL: a tool a script merely PASSES THROUGH cat reached the derivation, so the reader is not command-scoped"
  exit 1
fi
if [ "${S_XSLT_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the shell-script tool, so the fixture does not model the class"
  exit 1
fi
if [ "${S_CTL_XSLT_PIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the tool on the cat control, so the fixture does not model the class"
  exit 1
fi
# ARM 21: the `.vapi` is in NIX_NINJA_OUTPUTS and the declared `.vala` is
# stamped; the floor is the declared `.gir` input and the declared `.vala`
# output, both of which carry whatever the reader does.
if [ "${AV_GIR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the vapigen fixture does not carry its OWN gir, so it is broken"; exit 2
fi
if [ "${AV_VALA_OUT:-0}" -lt 1 ]; then
  echo "NO ANSWER: the vapigen fixture does not carry its DECLARED .vala output, so it is broken"; exit 2
fi
echo "ki18n catalogs-in=$KI_IN tree-out=$KI_OUT ts-tree=$KI_TS (must be 0; floor stamp=$KI_FLOOR)"
if [ "$KI_FLOOR" -lt 1 ]; then echo "NO ANSWER: the KI18n edge's own stamp is not in its derivation"; exit 2; fi
if [ "$KI_IN" -lt 1 ] || [ "$KI_OUT" -lt 1 ]; then
  echo "FAIL: a KI18n catalog edge lost its catalogs or the translations it writes"
  exit 1
fi
if [ "$KI_TS" -ge 1 ]; then
  echo "FAIL: a KI18n edge with nothing to convert declares the translation tree its sibling fills"
  exit 1
fi
echo "install-named out=$KCM_OUT required=$KCM_REQ two-namers=$KCM_TWO (must be 0; floor stamp=$KCM_FLOOR)"
if [ "$KCM_FLOOR" -lt 1 ]; then echo "NO ANSWER: the KCM edge's own output is not in its derivation"; exit 2; fi
if [ "$KCM_OUT" -lt 1 ]; then
  echo "FAIL: a file only the install script names is not an output of the edge that writes it"
  exit 1
fi
if [ "$KCM_REQ" -lt 1 ]; then
  echo "FAIL: an empty file may stand in for one the install copies"
  exit 1
fi
if [ "$KCM_TWO" -ge 1 ]; then
  echo "FAIL: a file two commands name was given to one of them"
  exit 1
fi
if [ "${AV_VAPI_OUT:-0}" -lt 1 ]; then
  echo "FAIL: the .vapi vapigen writes did not reach NIX_NINJA_OUTPUTS - the install will read a file that stays in the sandbox"
  exit 1
fi
if [ "${AV_TOUCH:-0}" -lt 1 ]; then
  echo "FAIL: the declared .vala vapigen never writes was not stamped - the task's written-output check will refuse it"
  exit 1
fi
if [ "${AV_PIN_OUTS:-0}" -ge 1 ] || [ "${AV_PIN_TOUCH:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the .vapi or the stamp, so the fixture does not model the class"
  exit 1
fi
# ARM 22: the climbed file and the relative file ride HERE and not at the
# pin; the climb prefixes ride make_dirs; the no-climb control stays
# make-dir-free on both sides (a banked rcc task must not move).
if [ "${Q_CLIMB:-0}" -lt 1 ] || [ "${Q_REL:-0}" -lt 1 ]; then
  echo "FAIL: a .qrc entry did not reach the emitted derivation (climb=$Q_CLIMB relative=$Q_REL)"
  exit 1
fi
if [ "${Q_DIRS:-0}" -lt 1 ]; then
  echo "FAIL: the .qrc climb's intermediate prefixes did not reach make_dirs - rcc will die Cannot find file on the un-normalized path"
  exit 1
fi
if [ "${Q_CTL_DIRS:-0}" -ge 1 ]; then
  echo "FAIL: a climb-free .qrc gained make_dirs (got $Q_CTL_DIRS) - every passing rcc task would re-key"
  exit 1
fi
if [ "${Q_PIN_CLIMB:-0}" -ge 1 ] || [ "${Q_PIN_REL:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the qrc entries, so the fixture does not model the class"
  exit 1
fi
# ARM 22b: the undeclared member rides HERE through deferral and not at
# aaefd48; the declared twin rides at HEAD and at aaefd48 alike (the
# generic route is live where the subject runs, so silence on the
# undeclared half is the defect, not a broken fixture). No pin drive: the
# pin's driver cannot run this fixture's tool shape at all.
if [ "${QB_MISS:-0}" -lt 1 ]; then
  echo "FAIL: the undeclared member did not reach the emitted derivation - the consumer carries nothing and rcc dies on the absent member"
  exit 1
fi
if [ "${QB_DEFER:-0}" -lt 1 ]; then
  echo "FAIL: the member arrived without deferral - for this drive deferral is the only route, so a carry without it means the fixture bound another way"
  exit 1
fi
if [ "${QB_BIND:-0}" -lt 1 ]; then
  echo "NO ANSWER: the declared generated-member twin carries nothing, so the bind half is broken"; exit 2
fi
if [ "${QB_AAE_TWIN:-0}" -lt 1 ]; then
  echo "NO ANSWER: the declared twin carries nothing at aaefd48, so the generic route the control assumes is gone"; exit 2
fi
if [ "${QB_AAE_MISS:-1}" -ge 1 ]; then
  echo "FAIL: aaefd48 already binds the undeclared member, so the deferral is not the delta"
  exit 1
fi
# ARM 22c: the self-output edge emits with no deferral.
if [ "${QS_OUT:-0}" -lt 1 ]; then
  echo "NO ANSWER: the self-output qrc drive emitted no outputs key, so the fixture is broken"; exit 2
fi
if [ "${QS_DEFER:-1}" != 0 ]; then
  echo "FAIL: the edge deferred on its own qrc output - the self-output guard is gone"
  exit 1
fi
# ARM 22d: the generated qrc binds HERE through deferral.
if [ "${QD_DEFER:-0}" -lt 1 ]; then
  echo "FAIL: the generated qrc arrived without deferral - for this drive deferral is the only route"
  exit 1
fi
if [ "${QD_QRC:-0}" -lt 1 ]; then
  echo "FAIL: the generated qrc did not reach the emitted derivation's inputs - the push half is broken"
  exit 1
fi
# ARM 22e: the control first, or a fixture that needs no member passes.
if [ "$QM_OLD_RC" = 0 ] || [ "${QM_WHY:-0}" -lt 1 ]; then
  echo "NO ANSWER: at aaefd48 the rcc run did not fail on the generated qrc's member, so arm 22e models nothing"; exit 2
fi
if [ "$QM_HERE_RC" != 0 ] || [ "$QM_HERE" != 'member text' ]; then
  echo "FAIL: a generated qrc's member did not reach the rcc run"; tail -n 3 "$S22E/here/build/drive.err"; exit 1
fi
# ARM 23: the copy DIRECTORY rides HERE and not at the pin; the absolute
# files and the declared input are the floor (they ride the generic
# absolute-file route on both sides, which is why the reader takes only
# directories). The pin carrying the files is the fixture's own proof the
# generic route is live.
if [ "${K_IN:-0}" -lt 1 ]; then
  echo "NO ANSWER: the cmake-copy fixture does not carry its OWN declared input, so it is broken"; exit 2
fi
if [ "${K_LIB:-0}" -lt 1 ] || [ "${K_DAT:-0}" -lt 1 ]; then
  echo "NO ANSWER: the cmake-copy fixture lost its absolute files, so the generic route it stands on is broken"; exit 2
fi
if [ "${K_LOC:-0}" -lt 1 ]; then
  echo "FAIL: a cmake -E copy_directory source did not reach the emitted derivation (locales=$K_LOC)"
  exit 1
fi
if [ "${K_PIN_LIB:-0}" -lt 1 ]; then
  echo "NO ANSWER: the pin lost the absolute files, so the generic route the control assumes is gone"; exit 2
fi
if [ "${K_PIN_LOC:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the copy directory, so the fixture does not model the class"
  exit 1
fi
# ARM 24: the source_dir tree rides HERE and not at the pin; the
# url-method twin's out-of-tree SOURCE_DIR rides the directory-argument
# reader, since no extract step declares it.
if [ "${E_SRC:-0}" -lt 1 ]; then
  echo "FAIL: the ExternalProject source_dir tree did not reach the emitted derivation - cmake -S will die on the absent dir"
  exit 1
fi
if [ "${E_DL:-0}" -lt 1 ]; then
  echo "FAIL: the url-method configure's out-of-tree SOURCE_DIR did not reach the emitted derivation - cmake -S will die on the absent dir"
  exit 1
fi
if [ "${E_PIN_SRC:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the source_dir tree, so the fixture does not model the class"
  exit 1
fi
if [ "${E_PIN_DL:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the url-method tree, so the fixture does not model the class"
  exit 1
fi
# ARM 25: the stamp is the floor on both sides; the html tree rides HERE,
# not on the html-off twin and not at the pin.
if [ "${O_STAMP:-0}" -lt 1 ]; then
  echo "NO ANSWER: the doxygen fixture does not carry its OWN stamp, so it is broken"; exit 2
fi
if [ "${O_HTML:-0}" -lt 1 ]; then
  echo "FAIL: the html tree a doxygen stamp edge writes did not reach NIX_NINJA_OUTPUTS - install will read a file that stays in the sandbox"
  exit 1
fi
if [ "${O_NOHTML:-1}" != 0 ]; then
  echo "FAIL: the GENERATE_HTML=NO edge gained an html output (got $O_NOHTML) - the reader does not answer the config"
  exit 1
fi
if [ -n "${O_PIN_STAMP+set}" ] && [ "$O_PIN_STAMP" -lt 1 ]; then
  echo "NO ANSWER: the pin's doxygen drive does not carry its stamp, so its missing html tree is not a reading"; exit 2
fi
if [ "${O_PIN_HTML:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the doxygen html tree, so the fixture does not model the class"
  exit 1
fi
# ARM 28: the declared step2 file is the floor; the final .prl rides HERE and
# not at the pin; the no-path edge is refused HERE and emitted at the pin.
if [ "${PR_STEP2:-0}" -lt 1 ]; then
  echo "NO ANSWER: the Qt step2 fixture does not carry its DECLARED step2 file, so it is broken"; exit 2
fi
if [ "${PR_OUT:-0}" -lt 1 ]; then
  echo "FAIL: the final .prl a Qt 6.12 step2 edge writes did not reach NIX_NINJA_OUTPUTS - qtbase's install will not find lib/libQt6Core.prl"
  exit 1
fi
if [ "${PR_REFUSED:-0}" -lt 1 ]; then
  echo "FAIL: a QtFinishPrlFile edge that names no final .prl was not refused by name - the next interface change drops the file in silence"
  exit 1
fi
if [ -z "${PR_PIN_OUT:-}" ] || [ -z "${PR_PIN_EMITS:-}" ]; then
  echo "NO ANSWER: the pin's Qt step2 control did not emit (pin outs=${PR_PIN_OUT:-unread} no-path=${PR_PIN_EMITS:-did not emit}), so the class is unmodelled"; exit 2
fi
if [ "$PR_PIN_OUT" -ge 1 ]; then
  echo "FAIL: the pin already carries the .prl, so the fixture does not model the class"
  exit 1
fi
# ARM 29: the declared schema is the floor; both headers ride HERE and
# neither at the pin.
if [ "${SB_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the schema bundle fixture does not carry its DECLARED schema, so it is broken"; exit 2
fi
if [ "${SB_DEF:-0}" -lt 1 ] || [ "${SB_IMPL:-0}" -lt 1 ]; then
  echo "FAIL: a registration bundle's implementation header did not reach the emitted derivation (default=${SB_DEF:-?}, implemented_in=${SB_IMPL:-?})"
  exit 1
fi
echo "schema bundle pin default=${SB_PIN_DEF:-unread} implemented_in=${SB_PIN_IMPL:-unread}"
if [ "${SB_PIN_DEF:-0}" -ge 1 ] || [ "${SB_PIN_IMPL:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries a registration bundle header, so the fixture does not model the class"
  exit 1
fi
# ARM 30: the declared file is the floor; the source dir rides HERE and the
# host stand-in and the build dir's bin do not. The pin is the other way on
# both halves: it reads the spelling against the build dir.
if [ "${DA_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the directory argument fixture does not carry its DECLARED file, so it is broken"; exit 2
fi
if [ "${DA_SRC:-0}" -lt 1 ] || [ "${DA_HOST:-0}" -ge 1 ] || [ "${DA_BUILD:-0}" -ge 1 ]; then
  echo "FAIL: a directory argument was not read from the directory the command runs in (source dir=${DA_SRC:-?}, host stand-in=${DA_HOST:-?}, build bin=${DA_BUILD:-?})"
  exit 1
fi
echo "dir arg pin source dir=${DA_PIN_SRC:-unread} host stand-in=${DA_PIN_HOST:-unread}"
if [ "${DA_PIN_SRC:-0}" -ge 1 ] || [ "${DA_PIN_HOST:-0}" -lt 1 ]; then
  echo "FAIL: the pin already reads the directory argument from the cd, so the fixture does not model the class"
  exit 1
fi
# ARM 31: the index is the floor; the tree is an output HERE and not at the pin.
if [ "${KT_IDX:-0}" -lt 1 ]; then
  echo "NO ANSWER: the katehighlightingindexer fixture does not declare its index, so it is broken"; exit 2
fi
if [ "${KT_TREE:-0}" -lt 1 ]; then
  echo "FAIL: the tree katehighlightingindexer writes is not a declared output"
  exit 1
fi
echo "kate pin tree=${KT_PIN_TREE:-unread}"
if [ "${KT_PIN_TREE:-0}" -ge 1 ]; then
  echo "FAIL: the pin already declares the katehighlightingindexer tree, so the fixture does not model the class"
  exit 1
fi
# ARM 39: the index pair is the floor; the XML directory is an output HERE and
# not at 5a02e3d^ (this arm's control, not the pin pair).
if [ "${DX_IDX:-0}" -lt 1 ]; then
  echo "NO ANSWER: the doxygen XML fixture does not declare its index, so it is broken"; exit 2
fi
if [ "${DX_TREE:-0}" -lt 1 ]; then
  echo "FAIL: the directory doxygen writes beside its index pair is not a declared output"
  exit 1
fi
echo "doxygen xml 5a02e3d^ tree=${DX_PIN_TREE:-unread}"
if [ "${DX_PIN_TREE:-0}" -ge 1 ]; then
  echo "FAIL: 5a02e3d^ already declares the doxygen XML directory, so the fixture does not model the class"
  exit 1
fi
# ARM 40: the archive is the floor; the archived directory is an output HERE
# and not at 5a02e3d^ (this arm's control, not the pin pair).
if [ "${TS_TAR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the tar tree fixture does not declare its archive, so it is broken"; exit 2
fi
if [ "${TS_TREE:-0}" -lt 1 ]; then
  echo "FAIL: the directory the command makes and archives is not a declared output"
  exit 1
fi
echo "tar tree 5a02e3d^ tree=${TS_PIN_TREE:-unread}"
if [ "${TS_PIN_TREE:-0}" -ge 1 ]; then
  echo "FAIL: 5a02e3d^ already declares the archived directory, so the fixture does not model the class"
  exit 1
fi
# ARM 41: floors, subjects, and the build step's root negative.
if [ "${QGN_CMAKELISTS:-0}" -lt 1 ]; then
  echo "NO ANSWER: the gn configure fixture does not carry its CMakeLists, so it is broken"; exit 2
fi
if [ "${QGN_CONF:-0}" -lt 1 ] || [ "${QGN_FIND:-0}" -lt 1 ]; then
  echo "FAIL: the gn configure step did not carry .cmake.conf or FindNinja.cmake (conf=${QGN_CONF:-?}, find=${QGN_FIND:-?})"
  exit 1
fi
if [ "${QGN_INS_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the gn install fixture does not declare its stamp, so it is broken"; exit 2
fi
if [ "${QGN_INSTALL:-0}" -lt 1 ]; then
  echo "FAIL: the gn install step did not declare its install dir"
  exit 1
fi
if [ "${QGN_COMPOSED:-0}" -lt 1 ]; then
  echo "FAIL: the gn build step did not carry its composed source tree"
  exit 1
fi
if [ "${QGN_ROOT_PROBE:-0}" -lt 1 ]; then
  echo "NO ANSWER: input_entry cannot find the gn build edge's declared stamp, so its root reading is not a reading"; exit 2
fi
if [ "${QGN_ROOT:-0}" -ge 1 ]; then
  echo "FAIL: the gn build step carried the root holding the build dir"
  exit 1
fi
echo "gn control (35bd0c8^): conf=${QGN_CTL_CONF:-unread} find=${QGN_CTL_FIND:-unread} composed=${QGN_CTL_COMPOSED:-unread} install=${QGN_CTL_INSTALL:-unread}"
if [ "${QGN_CTL_CONF:-0}" -ge 1 ] || [ "${QGN_CTL_FIND:-0}" -ge 1 ] \
   || [ "${QGN_CTL_COMPOSED:-0}" -ge 1 ] || [ "${QGN_CTL_INSTALL:-0}" -ge 1 ]; then
  echo "FAIL: 35bd0c8^ already carries a gn subject, so the fixture does not model the class"
  exit 1
fi
# ARM 42: the seed is the floor; both includes ride HERE and neither at 37e658c^.
if [ "${TG_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the TableGen fixture does not carry its declared seed, so it is broken"; exit 2
fi
if [ "${TG_SUBJ:-0}" -lt 1 ] || [ "${TG_SUBJ2:-0}" -lt 1 ]; then
  echo "FAIL: TableGen's include closure did not reach the emitted derivation (include=${TG_SUBJ:-?}, include-of-include=${TG_SUBJ2:-?})"; exit 1
fi
echo "tablegen control (37e658c^) include=${TG_CTL:-unread} include-of-include=${TG_CTL2:-unread}"
if [ "${TG_CTL:-0}" -ge 1 ] || [ "${TG_CTL2:-0}" -ge 1 ]; then
  echo "FAIL: 37e658c^ already carries a TableGen include, so the fixture does not model the class"; exit 1
fi
# ARM 43: the named document is the floor; both parts ride HERE and neither at 37e658c^.
if [ "${XI_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the XInclude fixture does not carry its declared document, so it is broken"; exit 2
fi
if [ "${XI_SUBJ:-0}" -lt 1 ] || [ "${XI_SUBJ2:-0}" -lt 1 ]; then
  echo "FAIL: an XInclude part did not reach the emitted derivation (part=${XI_SUBJ:-?}, part-of-part=${XI_SUBJ2:-?})"; exit 1
fi
echo "xinclude control (37e658c^) part=${XI_CTL:-unread} part-of-part=${XI_CTL2:-unread}"
if [ "${XI_CTL:-0}" -ge 1 ] || [ "${XI_CTL2:-0}" -ge 1 ]; then
  echo "FAIL: 37e658c^ already carries an XInclude part, so the fixture does not model the class"; exit 1
fi
# ARM 44: the document is the floor; both fragments ride HERE and neither at 37e658c^.
if [ "${RS_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the rst fixture does not carry its declared document, so it is broken"; exit 2
fi
if [ "${RS_SUBJ:-0}" -lt 1 ] || [ "${RS_SUBJ2:-0}" -lt 1 ]; then
  echo "FAIL: an rst include did not reach the emitted derivation (include=${RS_SUBJ:-?}, include-of-include=${RS_SUBJ2:-?})"; exit 1
fi
echo "rst control (37e658c^) include=${RS_CTL:-unread} include-of-include=${RS_CTL2:-unread}"
if [ "${RS_CTL:-0}" -ge 1 ] || [ "${RS_CTL2:-0}" -ge 1 ]; then
  echo "FAIL: 37e658c^ already carries an rst include, so the fixture does not model the class"; exit 1
fi
# ARM 45: the manifest is the floor; both listed files ride HERE and neither at 37e658c^.
if [ "${GR_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the gresource fixture does not carry its declared manifest, so it is broken"; exit 2
fi
if [ "${GR_SUBJ:-0}" -lt 1 ] || [ "${GR_SUBJ2:-0}" -lt 1 ]; then
  echo "FAIL: a file a gresource manifest lists did not reach the emitted derivation (beside=${GR_SUBJ:-?}, sourcedir=${GR_SUBJ2:-?})"; exit 1
fi
echo "gresource control (37e658c^) beside=${GR_CTL:-unread} sourcedir=${GR_CTL2:-unread}"
if [ "${GR_CTL:-0}" -ge 1 ] || [ "${GR_CTL2:-0}" -ge 1 ]; then
  echo "FAIL: 37e658c^ already carries a gresource file, so the fixture does not model the class"; exit 1
fi
# ARM 46: the data file is the floor; the module and its sibling ride HERE and neither at 37e658c^.
if [ "${PM_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the python -m fixture does not carry its declared data file, so it is broken"; exit 2
fi
if [ "${PM_SUBJ:-0}" -lt 1 ] || [ "${PM_SUBJ2:-0}" -lt 1 ]; then
  echo "FAIL: the package a python -m module names did not reach the emitted derivation (module=${PM_SUBJ:-?}, sibling=${PM_SUBJ2:-?})"; exit 1
fi
echo "python -m control (37e658c^) module=${PM_CTL:-unread} sibling=${PM_CTL2:-unread}"
if [ "${PM_CTL:-0}" -ge 1 ] || [ "${PM_CTL2:-0}" -ge 1 ]; then
  echo "FAIL: 37e658c^ already carries the python -m package, so the fixture does not model the class"; exit 1
fi
# ARM 47: the declared decl file is the floor; the header dir's file and the
# source doc dir's main file ride HERE and not at the pin.
if [ "${GK_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the gtkdoc fixture does not carry its DECLARED decl file, so it is broken"; exit 2
fi
if [ "${GK_HDR:-0}" -lt 1 ] || [ "${GK_MAIN:-0}" -lt 1 ]; then
  echo "FAIL: a gtkdoc source dir did not reach the emitted derivation (hdrdir=${GK_HDR:-?}, docdir main=${GK_MAIN:-?})"
  exit 1
fi
if [ "$GK_REP" -ne 3 ]; then
  echo "FAIL: a gtkdoc edge declares $GK_REP of the 3 reports gtkdoc-mkdb writes"
  exit 1
fi
echo "gtkdoc pin hdrdir=${GK_PIN_HDR:-unread} docdir main=${GK_PIN_MAIN:-unread}"
if [ "${GK_PIN_HDR:-0}" -ge 1 ] || [ "${GK_PIN_MAIN:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries a gtkdoc source dir, so the fixture does not model the class"
  exit 1
fi
# ARM 49: the declared gir file is the floor; the resolved libpcap.vapi rides
# HERE and not at the pin.
if [ "${VL_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the valac fixture does not carry its DECLARED gir file, so it is broken"; exit 2
fi
if [ "${VL_VAPI:-0}" -lt 1 ]; then
  echo "FAIL: valac's resolved libpcap.vapi did not reach the emitted derivation"
  exit 1
fi
echo "valac pin vapi=${VL_PIN_VAPI:-unread}"
if [ "${VL_PIN_VAPI:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries libpcap.vapi, so the fixture does not model the class"
  exit 1
fi
# ARM 50: the declared .wsdl is the floor; the imported .xsd rides HERE and
# not at the pin.
if [ "${KD_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the kdwsdl2cpp fixture does not carry its DECLARED .wsdl, so it is broken"; exit 2
fi
if [ "${KD_XSD:-0}" -lt 1 ]; then
  echo "FAIL: kdwsdl2cpp's imported ws-discovery.xsd did not reach the emitted derivation"
  exit 1
fi
echo "kdwsdl pin xsd=${KD_PIN_XSD:-unread}"
if [ "${KD_PIN_XSD:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries the imported .xsd, so the fixture does not model the class"
  exit 1
fi
# ARM 32: the docbook is the floor; the catalog and the DTD's store path
# ride HERE and neither at the pin.
if [ "${MP_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the meinproc fixture does not carry its DECLARED docbook, so it is broken"; exit 2
fi
if [ "${MP_CAT:-0}" -lt 1 ] || [ "${MP_SRC:-0}" -lt 1 ]; then
  echo "FAIL: meinproc's customization tree or the store path its DTD names did not reach the emitted derivation (catalog=${MP_CAT:-?}, srcs=${MP_SRC:-?})"
  exit 1
fi
echo "meinproc pin catalog=${MP_PIN_CAT:-unread} srcs=${MP_PIN_SRC:-unread}"
if [ "${MP_PIN_CAT:-0}" -ge 1 ] || [ "${MP_PIN_SRC:-0}" -ge 1 ]; then
  echo "FAIL: the pin already carries meinproc's customization tree or its DTD's store path, so the fixture does not model the class"
  exit 1
fi
# ARM 33: the declared proto is the fixture's floor and the import the
# reader's; the root's sentinel rides only at the pin, whose directory arm
# carries any climbing directory argument whole.
if [ "${PW_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the protoc_wrapper fixture does not carry its DECLARED proto, so it is broken"; exit 2
fi
if [ "${PW_DEP:-0}" -lt 1 ] || [ "${PW_ROOT:-0}" -ge 1 ]; then
  echo "FAIL: a protoc_wrapper include root was carried whole or its import was not resolved through it (import=${PW_DEP:-?}, root sentinel=${PW_ROOT:-?})"
  exit 1
fi
echo "protoc_wrapper pin root sentinel=${PW_PIN_ROOT:-unread}"
if [ "${PW_PIN_ROOT:-0}" -lt 1 ]; then
  echo "FAIL: the pin does not carry the include root whole, so the fixture does not model the class"
  exit 1
fi
# ---- ARM 35: a link's objects named only through GN response files --------
# MEASURED on qtwebengine 6.140.0 (round 6fd3wbd5): the libQt6WebEngineCore
# link passes @objects.rsp @archives.rsp @ldir.rsp @lflags.rsp @libs.rsp, and
# the objects come from a nested ninja graph, so no edge declares them. GN
# quotes each token, and the scan split on whitespace ("6516 token(s), 0 dir(s),
# 0 file(s) uploaded"); the scan also shared the single rewritten-copy slot's
# guard, so archives.rsp was never read. ld then reported 7,831 missing files.
# objects.rsp here holds a QUOTED path (the tokenizer's subject); archives.rsp
# holds an UNQUOTED one (the every-@file subject), so each fix fails its own
# assertion when reverted. Nothing declares either file, and the blanket is
# off, so only the scan can carry them. The control is 749d4ce^, which must
# carry neither, or the fixture does not model the class.
S35=$D/rspquoted; B35=$S35/build
# The relaunch on 32625b9 then failed the same link on two more shapes, each
# asserted below against $RSPA_REV (the last revision without their fix):
# GN spells an object whose source sits outside its root
# `obj/ABS_PATH/<absolute source path>.o`, which repeats an ancestor of the
# build dir mid-token, and the whole-content ancestor rewrite mangled it
# (6514 of 6516 objects); and lflags.rsp, a later @file no edge produces, was
# scanned but never itself uploaded, so gcc passed `@.../lflags.rsp` to ld.
mkdir -p "$B35/obj" "$B35/obj/ABS_PATH$S35/src"
: > "$B35/obj/a.o"; : > "$B35/obj/b.a"; : > "$B35/obj/ABS_PATH$S35/src/c.o"
printf '"%s/obj/a.o"\n"%s/obj/ABS_PATH%s/src/c.o"\n' "$B35" "$B35" "$S35" > "$B35/objects.rsp"
printf '%s/obj/b.a\n' "$B35" > "$B35/archives.rsp"
printf '%s\n' '-Wl,-O1' > "$B35/lflags.rsp"
cat > "$B35/build.ninja" <<EOF
rule ld
  command = $CC/bin/gcc -shared -o \$out @$B35/objects.rsp @$B35/archives.rsp @$B35/lflags.rsp
build libx.so: ld
EOF
drive "$NN" "$TASK" "$B35" libx.so > "$D/rspquoted.json" \
  || { echo "NO ANSWER: the response-file link drive did not emit a derivation"; tail -3 "$B35/drive.err"; exit 2; }
R35_OBJ=$(carries_inputs "$D/rspquoted.json" 'obj/a.o')
R35_AR=$(carries_inputs "$D/rspquoted.json" 'obj/b.a')
drive "$RSPQ_DRV" "$RSPQ_TASK" "$B35" libx.so > "$D/rspquoted.ctl.json" \
  || { echo "NO ANSWER: the control driver did not emit the response-file link"; tail -3 "$B35/drive.err"; exit 2; }
R35_CTL_OBJ=$(carries_inputs "$D/rspquoted.ctl.json" 'obj/a.o')
R35_CTL_AR=$(carries_inputs "$D/rspquoted.ctl.json" 'obj/b.a')
echo "response-file link carries quoted=$R35_OBJ second-file=$R35_AR  control($RSPQ_REV): quoted=$R35_CTL_OBJ second-file=$R35_CTL_AR"
if [ "${R35_CTL_OBJ:-0}" -ge 1 ] || [ "${R35_CTL_AR:-0}" -ge 1 ]; then
  echo "NO ANSWER: $RSPQ_REV already carries a response file's objects, so the fixture does not model the class"; exit 2
fi
if [ "${R35_OBJ:-0}" -lt 1 ]; then
  echo "FAIL: a quoted response-file token is not carried"; exit 1
fi
if [ "${R35_AR:-0}" -lt 1 ]; then
  echo "FAIL: the second @file of an edge is not scanned"; exit 1
fi
R35_ABS=$(carries_inputs "$D/rspquoted.json" 'obj/ABS_PATH/')
R35_LF=$(carries_inputs "$D/rspquoted.json" 'lflags.rsp')
drive "$RSPA_DRV" "$RSPA_TASK" "$B35" libx.so > "$D/rspquoted.ctla.json" \
  || { echo "NO ANSWER: the $RSPA_REV driver did not emit the response-file link"; tail -3 "$B35/drive.err"; exit 2; }
R35_CA_ABS=$(carries_inputs "$D/rspquoted.ctla.json" 'obj/ABS_PATH/')
R35_CA_LF=$(carries_inputs "$D/rspquoted.ctla.json" 'lflags.rsp')
R35_CA_OBJ=$(carries_inputs "$D/rspquoted.ctla.json" 'obj/a.o')
echo "response-file link carries abs-path-object=$R35_ABS undeclared-rsp=$R35_LF  control($RSPA_REV): abs-path-object=$R35_CA_ABS undeclared-rsp=$R35_CA_LF quoted=$R35_CA_OBJ"
if [ "${R35_CA_OBJ:-0}" -lt 1 ]; then
  echo "NO ANSWER: $RSPA_REV does not carry the quoted object it already fixed, so its drive is broken"; exit 2
fi
if [ "${R35_CA_ABS:-0}" -ge 1 ] || [ "${R35_CA_LF:-0}" -ge 1 ]; then
  echo "NO ANSWER: $RSPA_REV already carries the ABS_PATH object or the undeclared @file, so the fixture does not model the class"; exit 2
fi
if [ "${R35_ABS:-0}" -lt 1 ]; then
  echo "FAIL: a response-file token repeating a build-dir ancestor mid-path is not carried"; exit 1
fi
if [ "${R35_LF:-0}" -lt 1 ]; then
  echo "FAIL: a later @file no edge produces is not itself carried"; exit 1
fi

# ---- ARMS 57 AND 58: the two ExternalProject readers 0.2.0-dev.147 added ---------
# ARM 57: `external_project_build_dir` declares the operand of `cmake --build`
# on an ExternalProject STEP (curl-impersonate's curl build step declared only
# its stamp, B 2026-12-12), and the same command on a non-step edge declares
# nothing (the reader is gated at the call). ARM 58: the install step declares
# the LAST `-DCMAKE_INSTALL_PREFIX` in `<tmp>/<name>-cfgcmd.txt` beside the
# mkdirs script's install dir (boringssl's `deps/install`). The mkdirs entry
# rides at the control too, so it is the floor proving the install reader ran
# there, and the cfgcmd prefix is the only delta. Shared control a6f8e7a, the
# parent of 56e1d53, which has neither reader; the first-versus-last half and
# the non-step half are scored at head only.
EPI_REV=$(git -C "$REPO" rev-parse "${NN_EPI_REV:-56e1d53~1}") || exit 2
EPI_DRV=${NN_EPI_DRV:-$(b "git+file://$REPO?rev=$EPI_REV#nix-ninja")}
EPI_TASK=${NN_EPI_TASK:-$(b "git+file://$REPO?rev=$EPI_REV#nix-ninja-task")}
S57=$D/epbuild; mkdir -p "$S57/build/deps/build/dep" "$S57/build/dep-prefix/src/dep-stamp"
: > "$S57/build/deps/build/dep/CMakeCache.txt"
cat > "$S57/build/build.ninja" <<EOF
rule bld
  command = cd $S57/build/deps/build/dep && $CMAKE_BIN --build . && $CMAKE_BIN -E touch $S57/build/dep-prefix/src/dep-stamp/dep-build
build dep-prefix/src/dep-stamp/dep-build: bld
rule other
  command = cd $S57/build/deps/build/dep && $CMAKE_BIN --build . && $CMAKE_BIN -E touch $S57/build/notastep.txt
build notastep.txt: other
EOF
drive "$NN" "$TASK" "$S57/build" dep-prefix/src/dep-stamp/dep-build > "$D/epbuild.json" \
  || { echo "NO ANSWER: the ExternalProject build-step drive did not emit a derivation"; tail -3 "$S57/build/drive.err"; exit 2; }
drive "$NN" "$TASK" "$S57/build" notastep.txt > "$D/epbuild.neg.json" \
  || { echo "NO ANSWER: the non-step cmake --build drive did not emit a derivation"; tail -3 "$S57/build/drive.err"; exit 2; }
drive "$EPI_DRV" "$EPI_TASK" "$S57/build" dep-prefix/src/dep-stamp/dep-build > "$D/epbuild.ctl.json" 2>/dev/null || true
[ -s "$D/epbuild.ctl.json" ] || { echo "NO ANSWER: $EPI_REV emitted no derivation for the build-step fixture, so its 0 is not a reading"; exit 2; }
B57=$(carries_outputs "$D/epbuild.json" ':deps/build/dep:')
B57_FLOOR=$(carries_outputs "$D/epbuild.json" ':dep-prefix/src/dep-stamp/dep-build:')
B57_NEG=$(carries_outputs "$D/epbuild.neg.json" ':deps/build/dep:')
B57_NEG_FLOOR=$(carries_outputs "$D/epbuild.neg.json" ':notastep.txt:')
B57_CTL=$(carries_outputs "$D/epbuild.ctl.json" ':deps/build/dep:')
B57_CTL_FLOOR=$(carries_outputs "$D/epbuild.ctl.json" ':dep-prefix/src/dep-stamp/dep-build:')
echo "ep build step dir=$B57 stamp(floor)=$B57_FLOOR; non-step dir=$B57_NEG (must be 0) stamp(floor)=$B57_NEG_FLOOR; control($EPI_REV) dir=$B57_CTL stamp(floor)=$B57_CTL_FLOOR"
if [ "${B57_FLOOR:-0}" -lt 1 ] || [ "${B57_NEG_FLOOR:-0}" -lt 1 ] || [ "${B57_CTL_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a build-step drive does not declare its own stamp, so its dir count is not a reading"; exit 2
fi
if [ "${B57_CTL:-0}" -ge 1 ]; then
  echo "NO ANSWER: $EPI_REV already declares the cmake --build dir, so the fixture does not model the class"; exit 2
fi
if [ "${B57:-0}" -lt 1 ]; then
  echo "FAIL: an ExternalProject build step does not declare the binary dir its cmake --build names"; exit 1
fi
if [ "${B57_NEG:-0}" -ge 1 ]; then
  echo "FAIL: a non-step edge running cmake --build declares the dir as a tree"; exit 1
fi
S58=$D/epinst; mkdir -p "$S58/build/deps/build/dep" "$S58/build/dep-prefix/tmp" "$S58/build/dep-prefix/src/dep-stamp"
cat > "$S58/build/dep-prefix/tmp/dep-mkdirs.cmake" <<EOF
file(MAKE_DIRECTORY
  "$S58/build/deps/build/dep"
  "$S58/build/dep-prefix"
  "$S58/build/dep-prefix/tmp"
)
EOF
# cfgcmd.txt as ExternalProject writes it: one `cmd='...'` line, arguments
# joined by `;`, placeholders unexpanded. Two prefixes: cmake applies the last.
printf "cmd='%s;-DCMAKE_INSTALL_PREFIX=%s/build/deps/first;-GNinja;-DCMAKE_INSTALL_PREFIX:PATH=%s/build/deps/install;-S;<SOURCE_DIR><SOURCE_SUBDIR>;-B;<BINARY_DIR>'\n" \
  "$CMAKE_BIN" "$S58" "$S58" > "$S58/build/dep-prefix/tmp/dep-cfgcmd.txt"
cat > "$S58/build/build.ninja" <<EOF
rule ins
  command = cd $S58/build/deps/build/dep && $CMAKE_BIN --build . --target install && $CMAKE_BIN -E touch $S58/build/dep-prefix/src/dep-stamp/dep-install
build dep-prefix/src/dep-stamp/dep-install: ins
EOF
drive "$NN" "$TASK" "$S58/build" dep-prefix/src/dep-stamp/dep-install > "$D/epinst.json" \
  || { echo "NO ANSWER: the ExternalProject install-step drive did not emit a derivation"; tail -3 "$S58/build/drive.err"; exit 2; }
drive "$EPI_DRV" "$EPI_TASK" "$S58/build" dep-prefix/src/dep-stamp/dep-install > "$D/epinst.ctl.json" 2>/dev/null || true
[ -s "$D/epinst.ctl.json" ] || { echo "NO ANSWER: $EPI_REV emitted no derivation for the install-step fixture, so its 0 is not a reading"; exit 2; }
I58=$(carries_outputs "$D/epinst.json" ':deps/install:')
I58_FIRST=$(carries_outputs "$D/epinst.json" ':deps/first:')
I58_FLOOR=$(carries_outputs "$D/epinst.json" ':dep-prefix:')
I58_CTL=$(carries_outputs "$D/epinst.ctl.json" ':deps/install:')
I58_CTL_FLOOR=$(carries_outputs "$D/epinst.ctl.json" ':dep-prefix:')
echo "ep install step last-prefix=$I58 first-prefix=$I58_FIRST (must be 0) mkdirs(floor)=$I58_FLOOR; control($EPI_REV) last-prefix=$I58_CTL mkdirs(floor)=$I58_CTL_FLOOR"
if [ "${I58_FLOOR:-0}" -lt 1 ] || [ "${I58_CTL_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the install step does not declare the mkdirs install dir, so the install reader did not run and the prefix count is not a reading"; exit 2
fi
if [ "${I58_CTL:-0}" -ge 1 ]; then
  echo "NO ANSWER: $EPI_REV already declares the configure record's prefix, so the fixture does not model the class"; exit 2
fi
if [ "${I58:-0}" -lt 1 ]; then
  echo "FAIL: an ExternalProject install step does not declare the prefix its configure record names"; exit 1
fi
if [ "${I58_FIRST:-0}" -ge 1 ]; then
  echo "FAIL: an install step declares an earlier -DCMAKE_INSTALL_PREFIX that cmake overrides"; exit 1
fi

# ---- ARM 59: a custom ExternalProject step's write into SOURCE_DIR ---------
# `external_project_custom_step_trees`: an ExternalProject_Add_Step without
# WORKING_DIRECTORY runs from the build root and writes `<SOURCE_DIR>/hello.c`
# by absolute path; the step declares SOURCE_DIR (named by the mkdirs script)
# as a tree. The same command on a non-step edge declares nothing. Control:
# the parent of the commit that added the reader.
CUS_REV=$(git -C "$REPO" rev-parse "${NN_CUS_REV:-d98e654~1}") || exit 2
CUS_DRV=${NN_CUS_DRV:-$(b "git+file://$REPO?rev=$CUS_REV#nix-ninja")}
CUS_TASK=${NN_CUS_TASK:-$(b "git+file://$REPO?rev=$CUS_REV#nix-ninja-task")}
S59=$D/epcustom
mkdir -p "$S59/build/deps/src/dep" "$S59/build/dep-prefix/tmp" "$S59/build/dep-prefix/src/dep-stamp"
printf 'int main(void){return 0;}\n' > "$S59/hello-edited.c"
# The mkdirs script in the shape CMake 4.5.0 writes: SOURCE_DIR alone, then
# BINARY_DIR first in the list.
cat > "$S59/build/dep-prefix/tmp/dep-mkdirs.cmake" <<EOF
if(NOT EXISTS "$S59/build/deps/src/dep")
  file(MAKE_DIRECTORY "$S59/build/deps/src/dep")
endif()
file(MAKE_DIRECTORY
  "$S59/build/dep-prefix/src/dep-build"
  "$S59/build/dep-prefix"
  "$S59/build/dep-prefix/tmp"
  "$S59/build/dep-prefix/src/dep-stamp"
  "$S59/build/dep-prefix/src"
  "$S59/build/dep-prefix/src/dep-stamp"
)
EOF
cat > "$S59/build/build.ninja" <<EOF
rule edit
  command = cd $S59/build && $CMAKE_BIN -E copy $S59/hello-edited.c $S59/build/deps/src/dep/hello.c && $CMAKE_BIN -E touch $S59/build/dep-prefix/src/dep-stamp/dep-edit
build dep-prefix/src/dep-stamp/dep-edit: edit
rule other
  command = cd $S59/build && $CMAKE_BIN -E copy $S59/hello-edited.c $S59/build/deps/src/dep/hello.c && $CMAKE_BIN -E touch $S59/build/notastep.txt
build notastep.txt: other
EOF
drive "$NN" "$TASK" "$S59/build" dep-prefix/src/dep-stamp/dep-edit > "$D/epcustom.json" \
  || { echo "NO ANSWER: the custom-step drive did not emit a derivation"; tail -3 "$S59/build/drive.err"; exit 2; }
drive "$NN" "$TASK" "$S59/build" notastep.txt > "$D/epcustom.neg.json" \
  || { echo "NO ANSWER: the non-step copy drive did not emit a derivation"; tail -3 "$S59/build/drive.err"; exit 2; }
drive "$CUS_DRV" "$CUS_TASK" "$S59/build" dep-prefix/src/dep-stamp/dep-edit > "$D/epcustom.ctl.json" 2>/dev/null || true
[ -s "$D/epcustom.ctl.json" ] || { echo "NO ANSWER: $CUS_REV emitted no derivation for the custom-step fixture, so its 0 is not a reading"; exit 2; }
C59=$(carries_outputs "$D/epcustom.json" ':deps/src/dep:')
C59_FLOOR=$(carries_outputs "$D/epcustom.json" ':dep-prefix/src/dep-stamp/dep-edit:')
C59_NEG=$(carries_outputs "$D/epcustom.neg.json" ':deps/src/dep:')
C59_NEG_FLOOR=$(carries_outputs "$D/epcustom.neg.json" ':notastep.txt:')
C59_CTL=$(carries_outputs "$D/epcustom.ctl.json" ':deps/src/dep:')
C59_CTL_FLOOR=$(carries_outputs "$D/epcustom.ctl.json" ':dep-prefix/src/dep-stamp/dep-edit:')
echo "ep custom step source dir=$C59 stamp(floor)=$C59_FLOOR; non-step dir=$C59_NEG (must be 0) stamp(floor)=$C59_NEG_FLOOR; control($CUS_REV) dir=$C59_CTL stamp(floor)=$C59_CTL_FLOOR"
if [ "${C59_FLOOR:-0}" -lt 1 ] || [ "${C59_NEG_FLOOR:-0}" -lt 1 ] || [ "${C59_CTL_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a custom-step drive does not declare its own output, so its dir count is not a reading"; exit 2
fi
if [ "${C59_CTL:-0}" -ge 1 ]; then
  echo "NO ANSWER: $CUS_REV already declares the custom step's SOURCE_DIR, so the fixture does not model the class"; exit 2
fi
if [ "${C59:-0}" -lt 1 ]; then
  echo "FAIL: a custom ExternalProject step does not declare the SOURCE_DIR it writes into"; exit 1
fi
if [ "${C59_NEG:-0}" -ge 1 ]; then
  echo "FAIL: a non-step edge writing into SOURCE_DIR declares the tree"; exit 1
fi

# ---- ARM 60: a shiboken binding edge's parse closure and written headers ---
# MEASURED on kcoreaddons 6.26.0 with Python bindings on (configuration B,
# 2026-12-13): the binding edge runs `cd <build>/python && shiboken6 ...
# --include-paths=<a>:<b>:... <src>/python/bindings.h <src>/python/
# typesystem_kcoreaddons.xml`; bindings.h includes the configure-time
# forwarding header `<build>/src/lib/KAboutComponent`, which includes the
# SOURCE header `kaboutdata.h` through a root named only in --include-paths,
# and the task died `'kaboutdata.h' file not found`. Its wrapper compiles
# then died on `kcoreaddons_python.h` and `kmemoryinfo_wrapper.h`, written
# by shiboken beside the declared sources and declared by no edge. Three
# hooks fix it: `shiboken_scan` plans the walk at task assembly (the
# `moc_scan` or_else), `shiboken_written_headers` in `undeclared_outputs`
# makes the headers outputs, and the same helper in `build_task_derivation`
# stamps them with `&& touch`. This arm reads all three in the emitted
# derivation; the fourth hook, the ride to consumers through the undeclared
# files chain, is not observable through a single-target `-t drv` drive and
# is not claimed here.
#
# THE TOOL IS A STUB under the build root, named by absolute host path (as
# arm 21's vapigen): the trigger matches the token's file name, and `-t drv`
# runs nothing. The argv keeps the real shape: the leading `cd`, two
# `:`-joined --include-paths values, a quoted --typesystem-paths, the
# positional header and typesystem from the SOURCE tree.
# Control: the parent of the first shiboken commit, where none of the four
# readings may be carried.
SHB_REV=$(git -C "$REPO" rev-parse "${NN_SHB_REV:-e94d06d}") || exit 2
SHB_DRV=${NN_SHB_DRV:-$(b "git+file://$REPO?rev=$SHB_REV#nix-ninja")}
SHB_TASK=${NN_SHB_TASK:-$(b "git+file://$REPO?rev=$SHB_REV#nix-ninja-task")}
S60=$D/shiboken/pkg
mkdir -p "$S60/src/lib" "$S60/python" "$S60/build/src/lib" "$S60/build/python/KCoreAddons" "$S60/build/tools"
printf '#include "kfoo.h"\nclass KAboutData {};\n' > "$S60/src/lib/kaboutdata.h"
printf 'struct KFoo {};\n' > "$S60/src/lib/kfoo.h"
printf '#include "kaboutdata.h"\n' > "$S60/build/src/lib/KAboutComponent"
printf '#include <KAboutComponent>\n' > "$S60/python/bindings.h"
printf '<typesystem package="KCoreAddons"/>\n' > "$S60/python/typesystem_kcoreaddons.xml"
printf '#!/bin/sh\nexit 0\n' > "$S60/build/tools/shiboken6"; chmod +x "$S60/build/tools/shiboken6"
printf 'rule shb\n  command = cd %s/build/python && %s/build/tools/shiboken6 --enable-pyside-extensions --include-paths=%s/src/lib/io/:%s/build/src/lib --include-paths=%s/src/lib --typesystem-paths="%s" --output-directory=%s/build/python %s/python/bindings.h %s/python/typesystem_kcoreaddons.xml\nbuild python/KCoreAddons/kcoreaddons_module_wrapper.cpp python/KCoreAddons/kaboutdata_wrapper.cpp: shb %s/python/bindings.h %s/python/typesystem_kcoreaddons.xml\n' \
  "$S60" "$S60" "$S60" "$S60" "$S60" "$S60" "$S60" "$S60" "$S60" "$S60" "$S60" > "$S60/build/build.ninja"
drive "$NN" "$TASK" "$S60/build" python/KCoreAddons/kcoreaddons_module_wrapper.cpp > "$D/shiboken.json" \
  || { echo "NO ANSWER: the shiboken drive did not emit a derivation"; tail -3 "$S60/build/drive.err"; exit 2; }
drive "$SHB_DRV" "$SHB_TASK" "$S60/build" python/KCoreAddons/kcoreaddons_module_wrapper.cpp > "$D/shiboken.ctl.json" \
  || { echo "NO ANSWER: $SHB_REV emitted no derivation for the shiboken fixture"; tail -3 "$S60/build/drive.err"; exit 2; }
shb_read() { # <json>: walk(kaboutdata.h) walk(kfoo.h) module-header wrapper-header touch
  printf '%s %s %s %s %s' "$(carries_inputs "$1" 'src/lib/kaboutdata.h')" "$(carries_inputs "$1" 'src/lib/kfoo.h')" \
    "$(carries_outputs "$1" 'KCoreAddons/kcoreaddons_python.h')" "$(carries_outputs "$1" 'KCoreAddons/kaboutdata_wrapper.h')" \
    "$(carries "$1" "touch '[^']*KCoreAddons/kcoreaddons_python[.]h'")"
}
SB_FLOOR=$(carries_outputs "$D/shiboken.json" 'KCoreAddons/kaboutdata_wrapper.cpp')
SB_CTL_FLOOR=$(carries_outputs "$D/shiboken.ctl.json" 'KCoreAddons/kaboutdata_wrapper.cpp')
read -r SB_WALK SB_WALK2 SB_MODH SB_WRAPH SB_TOUCH <<EOT
$(shb_read "$D/shiboken.json")
EOT
read -r SBC_WALK SBC_WALK2 SBC_MODH SBC_WRAPH SBC_TOUCH <<EOT
$(shb_read "$D/shiboken.ctl.json")
EOT
echo "shiboken walk kaboutdata.h=$SB_WALK kfoo.h=$SB_WALK2 outputs python.h=$SB_MODH wrapper.h=$SB_WRAPH touch=$SB_TOUCH floor=$SB_FLOOR; control($SHB_REV) $SBC_WALK $SBC_WALK2 $SBC_MODH $SBC_WRAPH $SBC_TOUCH floor=$SB_CTL_FLOOR"
if [ "${SB_FLOOR:-0}" -lt 1 ] || [ "${SB_CTL_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a shiboken drive does not declare its own wrapper source, so its counts are not readings"; exit 2
fi
if [ "$((SBC_WALK + SBC_WALK2 + SBC_MODH + SBC_WRAPH + SBC_TOUCH))" -ge 1 ]; then
  echo "NO ANSWER: $SHB_REV already carries part of the shiboken fix, so the fixture does not model the class"; exit 2
fi
if [ "${SB_WALK:-0}" -lt 1 ] || [ "${SB_WALK2:-0}" -lt 1 ]; then
  echo "FAIL: a shiboken edge does not carry the source headers its parse reaches through --include-paths"; exit 1
fi
if [ "${SB_MODH:-0}" -lt 1 ] || [ "${SB_WRAPH:-0}" -lt 1 ]; then
  echo "FAIL: a shiboken edge does not output the module and wrapper headers it writes"; exit 1
fi
if [ "${SB_TOUCH:-0}" -lt 1 ]; then
  echo "FAIL: a shiboken edge does not stamp the headers it may not write"; exit 1
fi

# ---- ARM 61: the script a g-ir-scanner filter command runs ----------------
# MEASURED on graphene 1.10.8 (configuration B, 2026-12-14, task drv
# `7jsrmzs70p3k0jm1qmbq029bn8qz7gfv`): the gir edge passes
# `'--identifier-filter-cmd=<python3> /build/source/src/identfilter.py'`, one
# argv token holding a command, no `cd`, the script in the SOURCE tree beside
# the build dir; no edge declares it and the scanner died `can't open file`.
# The scanner is arm 7's stub; the filelist names one in-tree header, which
# is the floor on both sides. Counted in NIX_NINJA_INPUTS: the argv names
# the script, so a whole-derivation grep reads it carried at the control.
# Control: ba05e7e, the parent of the reader's commit.
GF_REV=$(git -C "$REPO" rev-parse "${NN_GF_REV:-ba05e7e}") || exit 2
GF_DRV=${NN_GF_DRV:-$(b "git+file://$REPO?rev=$GF_REV#nix-ninja")}
GF_TASK=${NN_GF_TASK:-$(b "git+file://$REPO?rev=$GF_REV#nix-ninja-task")}
S61=$D/girfilter; mkdir -p "$S61/source/src" "$S61/source/build"
printf 'import sys\n' > "$S61/source/src/identfilter.py"
printf 'struct G;\n' > "$S61/source/src/g.h"
printf '%s/source/src/g.h\n' "$S61" > "$S61/source/build/fl"
printf "rule gir\n  command = env CC=gcc %s/g-ir-scanner --namespace=G '--identifier-filter-cmd=python3 %s/source/src/identfilter.py' --filelist=%s/source/build/fl --output %s/source/build/G-1.0.gir\nbuild G-1.0.gir: gir\n" \
  "$S7" "$S61" "$S61" "$S61" > "$S61/source/build/build.ninja"
drive "$NN" "$TASK" "$S61/source/build" G-1.0.gir > "$D/girfilter.json" \
  || { echo "NO ANSWER: the gir filter drive did not emit a derivation"; tail -3 "$S61/source/build/drive.err"; exit 2; }
drive "$GF_DRV" "$GF_TASK" "$S61/source/build" G-1.0.gir > "$D/girfilter.ctl.json" \
  || { echo "NO ANSWER: $GF_REV emitted no derivation for the gir filter fixture"; tail -3 "$S61/source/build/drive.err"; exit 2; }
GF_FLOOR=$(carries_inputs "$D/girfilter.json" 'src/g.h')
GF_CTL_FLOOR=$(carries_inputs "$D/girfilter.ctl.json" 'src/g.h')
GF=$(carries_inputs "$D/girfilter.json" 'src/identfilter.py')
GF_CTL=$(carries_inputs "$D/girfilter.ctl.json" 'src/identfilter.py')
echo "gir filter script here=$GF floor=$GF_FLOOR; control($GF_REV) $GF_CTL floor=$GF_CTL_FLOOR"
if [ "${GF_FLOOR:-0}" -lt 1 ] || [ "${GF_CTL_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a gir filter drive does not carry its own filelist header, so its counts are not readings"; exit 2
fi
if [ "${GF_CTL:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GF_REV already carries the filter script, so the fixture does not model the class"; exit 2
fi
if [ "${GF:-0}" -lt 1 ]; then
  echo "FAIL: a g-ir-scanner edge does not carry the script its filter command runs - the scanner will die can't open file"; exit 1
fi

# ---- ARM 62: the directory a perl command glues to -I ---------------------
# MEASURED on libical 3.0.20 (configuration B, 2026-12-14): the generator
# edges run `cd <build>/src/libical && <perl> -I/build/source/scripts/
# /build/source/scripts//mkderivedproperties.pl ... > <out>`, the script
# requires `readvaluesfile.pl` from that directory, and the glued spelling
# (task drv `yra137j7`) carried the script alone and died `Can't locate
# readvaluesfile.pl in @INC` while the separated `-I /build/source/scripts/`
# (task drv `kszdnkb9`) carried the directory and ran. The program is a stub
# named `perl` (the trigger reads the program's file name; `-t drv` runs
# nothing). The script itself is named on the command line, so it is the
# floor on both sides. Control: 7c426df, the parent of the fix.
GP_REV=$(git -C "$REPO" rev-parse "${NN_GP_REV:-7c426df}") || exit 2
GP_DRV=${NN_GP_DRV:-$(b "git+file://$REPO?rev=$GP_REV#nix-ninja")}
GP_TASK=${NN_GP_TASK:-$(b "git+file://$REPO?rev=$GP_REV#nix-ninja-task")}
S62=$D/perlinc; mkdir -p "$S62/source/scripts" "$S62/source/build/src/lib" "$S62/tools"
printf 'require "helper.pl";\n' > "$S62/source/scripts/gen.pl"
printf '1;\n' > "$S62/source/scripts/helper.pl"
printf '#!/bin/sh\nexit 0\n' > "$S62/tools/perl"; chmod +x "$S62/tools/perl"
printf 'rule gen\n  command = cd %s/source/build/src/lib && %s/tools/perl -I%s/source/scripts/ %s/source/scripts//gen.pl -c > %s/source/build/src/lib/out.c\nbuild src/lib/out.c: gen\n' \
  "$S62" "$S62" "$S62" "$S62" "$S62" > "$S62/source/build/build.ninja"
drive "$NN" "$TASK" "$S62/source/build" src/lib/out.c > "$D/perlinc.json" \
  || { echo "NO ANSWER: the perl -I drive did not emit a derivation"; tail -3 "$S62/source/build/drive.err"; exit 2; }
drive "$GP_DRV" "$GP_TASK" "$S62/source/build" src/lib/out.c > "$D/perlinc.ctl.json" \
  || { echo "NO ANSWER: $GP_REV emitted no derivation for the perl -I fixture"; tail -3 "$S62/source/build/drive.err"; exit 2; }
PI_FLOOR=$(carries_inputs "$D/perlinc.json" 'scripts/gen.pl')
PI_CTL_FLOOR=$(carries_inputs "$D/perlinc.ctl.json" 'scripts/gen.pl')
PI=$(carries_inputs "$D/perlinc.json" 'scripts/helper.pl')
PI_CTL=$(carries_inputs "$D/perlinc.ctl.json" 'scripts/helper.pl')
echo "perl -I helper here=$PI floor=$PI_FLOOR; control($GP_REV) $PI_CTL floor=$PI_CTL_FLOOR"
if [ "${PI_FLOOR:-0}" -lt 1 ] || [ "${PI_CTL_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a perl -I drive does not carry the script it names, so its counts are not readings"; exit 2
fi
if [ "${PI_CTL:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GP_REV already carries the -I directory, so the fixture does not model the class"; exit 2
fi
if [ "${PI:-0}" -lt 1 ]; then
  echo "FAIL: a perl command does not carry the directory it glues to -I - the script will die Can't locate in @INC"; exit 1
fi

# ---- ARM 63: the modules beside a python program named without .py --------
# MEASURED on libqmi (configuration B, 2026-12-14, task drv `1fsffbxx`): the
# edge runs `/build/source/build-aux/qmi-codegen/qmi-codegen --input ...
# --output ...`, a python script by its shebang with no `.py` in its name,
# and it imports `Client` from beside it; the task carried the script alone
# and died `No module named 'Client'` (libmbim the same, `ObjectList`). The
# fixture takes libmbim's production shape (stored drv `0jdq14m8`): a `cd`
# into a build subdir, then the program by absolute path in the SOURCE tree
# beside the build dir, its shebang an absolute store-style interpreter; the
# script itself is the floor on both sides. Control: 68224e1, the parent of
# the fix.
GY_REV=$(git -C "$REPO" rev-parse "${NN_GY_REV:-68224e1}") || exit 2
GY_DRV=${NN_GY_DRV:-$(b "git+file://$REPO?rev=$GY_REV#nix-ninja")}
GY_TASK=${NN_GY_TASK:-$(b "git+file://$REPO?rev=$GY_REV#nix-ninja-task")}
S63=$D/pyprog; mkdir -p "$S63/source/build-aux/codegen" "$S63/source/data" "$S63/source/build/src/glib"
printf '#!/nix/store/00000000000000000000000000000000-python3-3.14/bin/python3\nimport Client\n' > "$S63/source/build-aux/codegen/codegen"
chmod +x "$S63/source/build-aux/codegen/codegen"
printf 'X = 1\n' > "$S63/source/build-aux/codegen/Client.py"
printf '{}\n' > "$S63/source/data/svc.json"
printf 'rule gen\n  command = cd %s/source/build/src/glib && %s/source/build-aux/codegen/codegen --input %s/source/data/svc.json --output gen\nbuild src/glib/gen.c: gen\n' \
  "$S63" "$S63" "$S63" > "$S63/source/build/build.ninja"
drive "$NN" "$TASK" "$S63/source/build" src/glib/gen.c > "$D/pyprog.json" \
  || { echo "NO ANSWER: the python program drive did not emit a derivation"; tail -3 "$S63/source/build/drive.err"; exit 2; }
drive "$GY_DRV" "$GY_TASK" "$S63/source/build" src/glib/gen.c > "$D/pyprog.ctl.json" \
  || { echo "NO ANSWER: $GY_REV emitted no derivation for the python program fixture"; tail -3 "$S63/source/build/drive.err"; exit 2; }
PY_FLOOR=$(carries_inputs "$D/pyprog.json" 'codegen/codegen:')
PY_CTL_FLOOR=$(carries_inputs "$D/pyprog.ctl.json" 'codegen/codegen:')
PY=$(carries_inputs "$D/pyprog.json" 'codegen/Client.py')
PY_CTL=$(carries_inputs "$D/pyprog.ctl.json" 'codegen/Client.py')
echo "python program sibling here=$PY floor=$PY_FLOOR; control($GY_REV) $PY_CTL floor=$PY_CTL_FLOOR"
if [ "${PY_FLOOR:-0}" -lt 1 ] || [ "${PY_CTL_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a python program drive does not carry the program it runs, so its counts are not readings"; exit 2
fi
if [ "${PY_CTL:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GY_REV already carries the program's sibling module, so the fixture does not model the class"; exit 2
fi
if [ "${PY:-0}" -lt 1 ]; then
  echo "FAIL: a python program named without .py does not carry the modules beside it - the import will fail"; exit 1
fi

# ---- ARM 64: a python codegen whose rule declares a name it never opens -----
# MEASURED on libqmi 1.36 (configuration B, 2026-12-14, task drv `2d9gkm5k`):
# `qmi-codegen` opens `opts.output + ".c"`, `".h"` and `".md"`, meson declares
# `.c`, `.h` and `.sections`, and the task died `declared output
# .../qmi-pbm.sections was not written by the command`; the `.md` it writes is
# what the gtk-doc edge reads by path and no edge declares. Subject: the
# stamp for the never-opened `.sections` and the `.md` as an output. Negative:
# libmbim's shape, whose script opens exactly what its rule declares, gets
# no stamp. Programs are in-tree python scripts by absolute path (`-t drv`
# runs nothing). Control: 20b7f88, the parent of the fix.
GC_REV=$(git -C "$REPO" rev-parse "${NN_GC_REV:-20b7f88}") || exit 2
GC_DRV=${NN_GC_DRV:-$(b "git+file://$REPO?rev=$GC_REV#nix-ninja")}
GC_TASK=${NN_GC_TASK:-$(b "git+file://$REPO?rev=$GC_REV#nix-ninja-task")}
S64=$D/codegen; mkdir -p "$S64/source/build-aux/qmi" "$S64/source/build-aux/mbim" "$S64/source/build/src/gen"
printf '#!/nix/store/00000000000000000000000000000000-python3-3.14/bin/python3\nc = open(opts.output + ".c", "w")\nh = open(opts.output + ".h", "w")\ns = open(opts.output + ".md", "w")\n' > "$S64/source/build-aux/qmi/qmi-codegen"
printf '#!/nix/store/00000000000000000000000000000000-python3-3.14/bin/python3\nc = open(opts.output + ".c", "w")\nh = open(opts.output + ".h", "w")\ns = open(opts.output + ".sections", "w")\n' > "$S64/source/build-aux/mbim/mbim-codegen"
chmod +x "$S64/source/build-aux/qmi/qmi-codegen" "$S64/source/build-aux/mbim/mbim-codegen"
printf 'rule qmi\n  command = %s/source/build-aux/qmi/qmi-codegen --input x.json --output src/gen/qmi-pbm\nrule mbim\n  command = %s/source/build-aux/mbim/mbim-codegen --input y.json --output src/gen/mbim-basic\nbuild src/gen/qmi-pbm.c src/gen/qmi-pbm.h src/gen/qmi-pbm.sections: qmi\nbuild src/gen/mbim-basic.c src/gen/mbim-basic.h src/gen/mbim-basic.sections: mbim\n' \
  "$S64" "$S64" > "$S64/source/build/build.ninja"
cg_read() { # <driver> <task> <tag>: floor stamp md mbim-stamp
  drive "$1" "$2" "$S64/source/build" src/gen/qmi-pbm.c > "$D/codegen-qmi.$3.json" \
    || { echo "NO ANSWER: the qmi codegen drive ($3) did not emit a derivation"; tail -3 "$S64/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S64/source/build" src/gen/mbim-basic.c > "$D/codegen-mbim.$3.json" \
    || { echo "NO ANSWER: the mbim codegen drive ($3) did not emit a derivation"; tail -3 "$S64/source/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/codegen-qmi.$3.json" 'src/gen/qmi-pbm.c') $(carries "$D/codegen-qmi.$3.json" "touch '[^']*qmi-pbm[.]sections'") $(carries_outputs "$D/codegen-qmi.$3.json" 'src/gen/qmi-pbm.md') $(carries "$D/codegen-mbim.$3.json" "touch '[^']*mbim-basic[.]sections'")"
}
CG_HERE=$(cg_read "$NN" "$TASK" here) || { echo "$CG_HERE"; exit 2; }
CG_CTL=$(cg_read "$GC_DRV" "$GC_TASK" ctl) || { echo "$CG_CTL"; exit 2; }
read -r CG_FLOOR CG_STAMP CG_MD CG_MBIM <<EOT
$CG_HERE
EOT
read -r CGC_FLOOR CGC_STAMP CGC_MD CGC_MBIM <<EOT
$CG_CTL
EOT
echo "codegen floor=$CG_FLOOR stamp=$CG_STAMP md=$CG_MD mbim-stamp=$CG_MBIM; control($GC_REV) floor=$CGC_FLOOR stamp=$CGC_STAMP md=$CGC_MD mbim-stamp=$CGC_MBIM"
if [ "${CG_FLOOR:-0}" -lt 1 ] || [ "${CGC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a codegen drive does not declare its own .c output, so its counts are not readings"; exit 2
fi
if [ "$((CGC_STAMP + CGC_MD))" -ge 1 ]; then
  echo "NO ANSWER: $GC_REV already stamps or declares the codegen's files, so the fixture does not model the class"; exit 2
fi
if [ "${CG_STAMP:-0}" -lt 1 ]; then
  echo "FAIL: a codegen's declared output it never opens is not stamped - the task's written-output check will fail"; exit 1
fi
if [ "${CG_MD:-0}" -lt 1 ]; then
  echo "FAIL: a file a codegen opens and no rule declares is not an output - its readers will not find it"; exit 1
fi
if [ "${CG_MBIM:-0}" -ge 1 ]; then
  echo "FAIL: a codegen whose rule declares what it opens is stamped - its emission moved"; exit 1
fi

# ---- ARM 65: a declared output configure already wrote ----------------------
# MEASURED on libical 3.0.20 (configuration B, 2026-12-14, task drv
# `kq8aw5bx`): CMake writes `src/libical-glib/i-cal-object.c` at configure
# time (`configure_file(COPYONLY)`) and ALSO lists it among the outputs of the
# source generator, which never writes it; the task died `declared output
# ... was not written by the command`. Fixture: a generator edge `cd`-ing into
# the build subdir, declaring its own `gen.c` (the floor), the configure-time
# `obj.c` (older than build.ninja: the subject, carried under .nn-configured
# and copied in, by names from the directory the command ends in, since
# outside a build the step runs elsewhere) and `placed.c` (newer than build.ninja, as an earlier pass
# leaves it: the negative, never seeded). Control: 2877a40, the parent.
GS_REV=$(git -C "$REPO" rev-parse "${NN_GS_REV:-2877a40}") || exit 2
GS_DRV=${NN_GS_DRV:-$(b "git+file://$REPO?rev=$GS_REV#nix-ninja")}
GS_TASK=${NN_GS_TASK:-$(b "git+file://$REPO?rev=$GS_REV#nix-ninja-task")}
S65=$D/cfgout; mkdir -p "$S65/source/tools" "$S65/source/build/src/glib"
printf '#!/bin/sh\nexit 0\n' > "$S65/source/tools/srcgen"; chmod +x "$S65/source/tools/srcgen"
printf 'int obj;\n' > "$S65/source/build/src/glib/obj.c"
touch -d '2026-01-01 00:00:00' "$S65/source/build/src/glib/obj.c"
printf 'rule gen\n  command = cd %s/source/build/src/glib && %s/source/tools/srcgen %s/source/tools\nbuild src/glib/gen.c src/glib/obj.c src/glib/placed.c: gen\n' \
  "$S65" "$S65" "$S65" > "$S65/source/build/build.ninja"
touch -d '2026-01-01 00:00:10' "$S65/source/build/build.ninja"
printf 'int placed;\n' > "$S65/source/build/src/glib/placed.c"
gs_read() { # <driver> <task> <tag>: floor seed-input cp placed-seed
  drive "$1" "$2" "$S65/source/build" src/glib/gen.c > "$D/cfgout.$3.json" \
    || { echo "NO ANSWER: the configure-output drive ($3) did not emit a derivation"; tail -3 "$S65/source/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/cfgout.$3.json" 'src/glib/gen.c') $(carries_inputs "$D/cfgout.$3.json" '.nn-configured/src/glib/obj.c') $(carries "$D/cfgout.$3.json" "test -e 'obj[.]c' || cp '../../[.]nn-configured/src/glib/obj[.]c' 'obj[.]c'") $(carries_inputs "$D/cfgout.$3.json" '.nn-configured/src/glib/placed.c')"
}
GS_HERE=$(gs_read "$NN" "$TASK" here) || { echo "$GS_HERE"; exit 2; }
GS_CTL=$(gs_read "$GS_DRV" "$GS_TASK" ctl) || { echo "$GS_CTL"; exit 2; }
read -r GS_FLOOR GS_SEED GS_CP GS_PLACED <<EOT
$GS_HERE
EOT
read -r GSC_FLOOR GSC_SEED GSC_CP GSC_PLACED <<EOT
$GS_CTL
EOT
echo "configure output floor=$GS_FLOOR seed=$GS_SEED cp=$GS_CP placed-seed=$GS_PLACED; control($GS_REV) floor=$GSC_FLOOR seed=$GSC_SEED cp=$GSC_CP placed-seed=$GSC_PLACED"
if [ "${GS_FLOOR:-0}" -lt 1 ] || [ "${GSC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a configure-output drive does not declare its own gen.c, so its counts are not readings"; exit 2
fi
if [ "$((GSC_SEED + GSC_CP))" -ge 1 ]; then
  echo "NO ANSWER: $GS_REV already seeds the configure-time output, so the fixture does not model the class"; exit 2
fi
if [ "${GS_SEED:-0}" -lt 1 ] || [ "${GS_CP:-0}" -lt 1 ]; then
  echo "FAIL: a declared output configure already wrote is not carried and copied in - the task's written-output check will fail"; exit 1
fi
if [ "${GS_PLACED:-0}" -ge 1 ]; then
  echo "FAIL: an output an earlier pass placed (newer than build.ninja) was seeded"; exit 1
fi

# ---- ARM 66: the header libical's source generator writes undeclared --------
# MEASURED on libical 3.0.20 (configuration B, 2026-12-14, failing compile
# drv `b3vks22p`): `ical-glib-src-generator` writes `libical-glib.h` under a
# fixed name in the directory it runs in, CMake declares it nowhere, and
# every TU including `libical-glib-private.h` died `libical-glib.h: No such
# file or directory`. Fixture: CMake's shape, a `cd` into the build subdir
# and the generator by absolute path. Negative: the same edge shape running
# another program declares no header. Control: ea8a7d6, the parent.
GG_REV=$(git -C "$REPO" rev-parse "${NN_GG_REV:-ea8a7d6}") || exit 2
GG_DRV=${NN_GG_DRV:-$(b "git+file://$REPO?rev=$GG_REV#nix-ninja")}
GG_TASK=${NN_GG_TASK:-$(b "git+file://$REPO?rev=$GG_REV#nix-ninja-task")}
S66=$D/icalgen; mkdir -p "$S66/source/tools" "$S66/source/build/bin" "$S66/source/build/src/glib"
for g in ical-glib-src-generator other-generator; do
  printf '#!/bin/sh\nexit 0\n' > "$S66/source/build/bin/$g"; chmod +x "$S66/source/build/bin/$g"
done
printf 'rule gen\n  command = cd %s/source/build/src/glib && %s/source/build/bin/ical-glib-src-generator %s/source/tools\nrule other\n  command = cd %s/source/build/src/glib && %s/source/build/bin/other-generator %s/source/tools\nbuild src/glib/i-cal-a.c src/glib/i-cal-a.h: gen\nbuild src/glib/o-a.c: other\n' \
  "$S66" "$S66" "$S66" "$S66" "$S66" "$S66" > "$S66/source/build/build.ninja"
gg_read() { # <driver> <task> <tag>: floor header other-header
  drive "$1" "$2" "$S66/source/build" src/glib/i-cal-a.c > "$D/icalgen.$3.json" \
    || { echo "NO ANSWER: the generator drive ($3) did not emit a derivation"; tail -3 "$S66/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S66/source/build" src/glib/o-a.c > "$D/icalgen-other.$3.json" \
    || { echo "NO ANSWER: the other-program drive ($3) did not emit a derivation"; tail -3 "$S66/source/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/icalgen.$3.json" 'src/glib/i-cal-a.c') $(carries_outputs "$D/icalgen.$3.json" 'src/glib/libical-glib.h') $(carries_outputs "$D/icalgen-other.$3.json" 'libical-glib.h')"
}
GG_HERE=$(gg_read "$NN" "$TASK" here) || { echo "$GG_HERE"; exit 2; }
GG_CTL=$(gg_read "$GG_DRV" "$GG_TASK" ctl) || { echo "$GG_CTL"; exit 2; }
read -r GG_FLOOR GG_HDR GG_OTHER <<EOT
$GG_HERE
EOT
read -r GGC_FLOOR GGC_HDR GGC_OTHER <<EOT
$GG_CTL
EOT
echo "ical generator floor=$GG_FLOOR header=$GG_HDR other-header=$GG_OTHER; control($GG_REV) floor=$GGC_FLOOR header=$GGC_HDR other-header=$GGC_OTHER"
if [ "${GG_FLOOR:-0}" -lt 1 ] || [ "${GGC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a generator drive does not declare its own i-cal-a.c, so its counts are not readings"; exit 2
fi
if [ "${GGC_HDR:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GG_REV already declares libical-glib.h, so the fixture does not model the class"; exit 2
fi
if [ "${GG_HDR:-0}" -lt 1 ]; then
  echo "FAIL: the header libical's generator writes is not an output - every libical-glib TU misses it"; exit 1
fi
if [ "${GG_OTHER:-0}" -ge 1 ]; then
  echo "FAIL: an edge running another program declares libical-glib.h - its emission moved"; exit 1
fi

# ---- ARM 67: a compile command that declares no depfile ---------------------
# MEASURED on NetworkManager 1.58.1 (configuration B, 2026-12-14, task drv
# `n8pkys5g`): a meson custom target runs `clang -target bpf -c
# ../src/core/bpf/clat.bpf.c -o ...` with no depfile and no `deps`, so
# discovery never ran and the task died `'clat.h' file not found`. Fixture:
# that shape with a header beside the source. Negative: a custom command that
# does not compile (bpftool's shape) on the same source carries no header.
# Control: bf92e9c, the parent.
GN_REV=$(git -C "$REPO" rev-parse "${NN_GN_REV:-bf92e9c}") || exit 2
GN_DRV=${NN_GN_DRV:-$(b "git+file://$REPO?rev=$GN_REV#nix-ninja")}
GN_TASK=${NN_GN_TASK:-$(b "git+file://$REPO?rev=$GN_REV#nix-ninja-task")}
S67=$D/nodepcc; mkdir -p "$S67/source/src/bpf" "$S67/source/build/src/bpf"
printf '#include "clat.h"\nint x;\n' > "$S67/source/src/bpf/clat.bpf.c"
printf '#define CLAT 1\n' > "$S67/source/src/bpf/clat.h"
# A second negative, the shape a2d6f8f closed: a `-c` that is not a compile
# (`tar -c`, `python3 -c`) handed to a program that is not a compiler driver.
printf 'rule cc\n  command = %s/bin/gcc -O2 -c ../src/bpf/clat.bpf.c -o src/bpf/clat.o\nrule gen\n  command = %s/bin/true gen object src/bpf/obj.o ../src/bpf/clat.bpf.c\nrule notcc\n  command = %s/bin/true -c ../src/bpf/clat.bpf.c src/bpf/notcc.o\nbuild src/bpf/clat.o: cc ../src/bpf/clat.bpf.c\nbuild src/bpf/obj.o: gen ../src/bpf/clat.bpf.c\nbuild src/bpf/notcc.o: notcc ../src/bpf/clat.bpf.c\n' \
  "$CC" "$CU" "$CU" > "$S67/source/build/build.ninja"
gn_read() { # <driver> <task> <tag>: floor header gen-header notcc-header
  drive "$1" "$2" "$S67/source/build" src/bpf/clat.o > "$D/nodepcc.$3.json" \
    || { echo "NO ANSWER: the depfile-less compile drive ($3) did not emit a derivation"; tail -3 "$S67/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S67/source/build" src/bpf/obj.o > "$D/nodepcc-gen.$3.json" \
    || { echo "NO ANSWER: the non-compile drive ($3) did not emit a derivation"; tail -3 "$S67/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S67/source/build" src/bpf/notcc.o > "$D/nodepcc-notcc.$3.json" \
    || { echo "NO ANSWER: the non-compiler -c drive ($3) did not emit a derivation"; tail -3 "$S67/source/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/nodepcc.$3.json" 'clat.bpf.c') $(carries_inputs "$D/nodepcc.$3.json" 'src/bpf/clat.h') $(carries_inputs "$D/nodepcc-gen.$3.json" 'clat.h') $(carries_inputs "$D/nodepcc-notcc.$3.json" 'clat.h')"
}
GN_HERE=$(gn_read "$NN" "$TASK" here) || { echo "$GN_HERE"; exit 2; }
GN_CTL=$(gn_read "$GN_DRV" "$GN_TASK" ctl) || { echo "$GN_CTL"; exit 2; }
read -r GN_FLOOR GN_HDR GN_GEN GN_NOTCC <<EOT
$GN_HERE
EOT
read -r GNC_FLOOR GNC_HDR GNC_GEN GNC_NOTCC <<EOT
$GN_CTL
EOT
echo "depfile-less compile floor=$GN_FLOOR header=$GN_HDR gen-header=$GN_GEN notcc-header=$GN_NOTCC; control($GN_REV) floor=$GNC_FLOOR header=$GNC_HDR gen-header=$GNC_GEN notcc-header=$GNC_NOTCC"
if [ "${GN_FLOOR:-0}" -lt 1 ] || [ "${GNC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a depfile-less compile drive does not carry its own source, so its counts are not readings"; exit 2
fi
if [ "${GNC_HDR:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GN_REV already carries the header, so the fixture does not model the class"; exit 2
fi
if [ "${GN_HDR:-0}" -lt 1 ]; then
  echo "FAIL: a compile command with no depfile does not carry the header its source includes"; exit 1
fi
if [ "${GN_GEN:-0}" -ge 1 ]; then
  echo "FAIL: a custom command that does not compile carries the source's header - its emission moved"; exit 1
fi
if [ "${GN_NOTCC:-0}" -ge 1 ]; then
  echo "FAIL: a -c handed to a program that is not a compiler driver carries the source's header - its emission moved"; exit 1
fi

# ---- ARM 68: the compiler a CC assignment hands a command by bare name ------
# MEASURED on NetworkManager 1.58.1 (configuration B, 2026-12-14, task drv
# `lqgp6awp`): meson runs g-ir-scanner under `env ... CC=gcc ...`, the
# scanner execs `gcc`, and the task's PATH carried only the wrapper `cc`
# resolves to (clang's, ahead of gcc on the outer PATH): `command 'gcc'
# failed: No such file or directory`. Here `cc` and `gcc` resolve to one
# wrapper, so the fixture hands a bare name that resolves elsewhere (swig,
# on the drive PATH) and reads its bin dir on the task's PATH. Negative: the
# same name assigned by absolute path asks PATH for nothing. Control:
# e35a961, the parent.
GA_REV2=$(git -C "$REPO" rev-parse "${NN_GA2_REV:-e35a961}") || exit 2
GA2_DRV=${NN_GA2_DRV:-$(b "git+file://$REPO?rev=$GA_REV2#nix-ninja")}
GA2_TASK=${NN_GA2_TASK:-$(b "git+file://$REPO?rev=$GA_REV2#nix-ninja-task")}
S68=$D/ccassign; mkdir -p "$S68/source/build"
printf 'rule bare\n  command = env CC=swig %s/bin/true gir out.gir\nrule abs\n  command = env CC=%s/bin/swig %s/bin/true gir abs.gir\nbuild out.gir: bare\nbuild abs.gir: abs\n' \
  "$CU" "$SWIG" "$CU" > "$S68/source/build/build.ninja"
ga2_read() { # <driver> <task> <tag>: floor bare abs
  drive "$1" "$2" "$S68/source/build" out.gir > "$D/ccassign.$3.json" \
    || { echo "NO ANSWER: the CC-assignment drive ($3) did not emit a derivation"; tail -3 "$S68/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S68/source/build" abs.gir > "$D/ccassign-abs.$3.json" \
    || { echo "NO ANSWER: the absolute-assignment drive ($3) did not emit a derivation"; tail -3 "$S68/source/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/ccassign.$3.json" 'out.gir') $(path_has "$D/ccassign.$3.json" "$SWIG/bin") $(path_has "$D/ccassign-abs.$3.json" "$SWIG/bin")"
}
GA2_HERE=$(ga2_read "$NN" "$TASK" here) || { echo "$GA2_HERE"; exit 2; }
GA2_CTL=$(ga2_read "$GA2_DRV" "$GA2_TASK" ctl) || { echo "$GA2_CTL"; exit 2; }
read -r GA2_FLOOR GA2_BARE GA2_ABS <<EOT
$GA2_HERE
EOT
read -r GA2C_FLOOR GA2C_BARE GA2C_ABS <<EOT
$GA2_CTL
EOT
echo "CC assignment floor=$GA2_FLOOR bare=$GA2_BARE abs=$GA2_ABS; control($GA_REV2) floor=$GA2C_FLOOR bare=$GA2C_BARE abs=$GA2C_ABS"
if [ "${GA2_FLOOR:-0}" -lt 1 ] || [ "${GA2C_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a CC-assignment drive does not declare its own output, so its counts are not readings"; exit 2
fi
if [ "${GA2C_BARE:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GA_REV2 already carries the assigned program, so the fixture does not model the class"; exit 2
fi
if [ "${GA2_BARE:-0}" -lt 1 ]; then
  echo "FAIL: the program a CC assignment names by bare name is not on the task's PATH"; exit 1
fi
if [ "${GA2_ABS:-0}" -ge 1 ]; then
  echo "FAIL: a CC assignment by absolute path put its program on PATH - its emission moved"; exit 1
fi

# ---- ARM 69: the program a python script's subprocess variable holds -------
# MEASURED on glibmm 2.90.0 (configuration B, 2026-12-14, task drv
# `yjjk6glx`): `compile-schemas.py` builds `cmd = [\n 'glib-compile-schemas',
# ...]` and runs `subprocess.run(cmd)`; the reader read only list literals,
# so the tool never reached PATH and the task died `FileNotFoundError`.
# Fixture: that shape naming swig (on the drive PATH). Negative: a script
# handing `subprocess.run` a variable no list is assigned to names nothing.
# Control: 4134f39, the parent.
SV_REV=$(git -C "$REPO" rev-parse "${NN_SV_REV:-4134f39}") || exit 2
SV_DRV=${NN_SV_DRV:-$(b "git+file://$REPO?rev=$SV_REV#nix-ninja")}
SV_TASK=${NN_SV_TASK:-$(b "git+file://$REPO?rev=$SV_REV#nix-ninja-task")}
S69=$D/subvar; mkdir -p "$S69/source/build-aux" "$S69/source/build"
printf "import subprocess\ncmd = [\n    'swig',\n    '--strict',\n]\nsubprocess.run(cmd, check=True)\n" > "$S69/source/build-aux/compile-schemas.py"
printf "import subprocess, sys\nargs = sys.argv[1:]\nsubprocess.run(args, check=True)\n" > "$S69/source/build-aux/run-args.py"
printf 'rule var\n  command = %s/bin/python3 %s/source/build-aux/compile-schemas.py gschemas.compiled\nrule novar\n  command = %s/bin/python3 %s/source/build-aux/run-args.py args.out\nbuild gschemas.compiled: var\nbuild args.out: novar\n' \
  "$PY3" "$S69" "$PY3" "$S69" > "$S69/source/build/build.ninja"
sv_read() { # <driver> <task> <tag>: floor var novar
  drive "$1" "$2" "$S69/source/build" gschemas.compiled > "$D/subvar.$3.json" \
    || { echo "NO ANSWER: the subprocess-variable drive ($3) did not emit a derivation"; tail -3 "$S69/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S69/source/build" args.out > "$D/subvar-none.$3.json" \
    || { echo "NO ANSWER: the unassigned-variable drive ($3) did not emit a derivation"; tail -3 "$S69/source/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/subvar.$3.json" 'gschemas.compiled') $(path_has "$D/subvar.$3.json" "$SWIG/bin") $(path_has "$D/subvar-none.$3.json" "$SWIG/bin")"
}
SV_HERE=$(sv_read "$NN" "$TASK" here) || { echo "$SV_HERE"; exit 2; }
SV_CTL=$(sv_read "$SV_DRV" "$SV_TASK" ctl) || { echo "$SV_CTL"; exit 2; }
read -r SV_FLOOR SV_VAR SV_NOVAR <<EOT
$SV_HERE
EOT
read -r SVC_FLOOR SVC_VAR SVC_NOVAR <<EOT
$SV_CTL
EOT
echo "subprocess variable floor=$SV_FLOOR var=$SV_VAR novar=$SV_NOVAR; control($SV_REV) floor=$SVC_FLOOR var=$SVC_VAR novar=$SVC_NOVAR"
if [ "${SV_FLOOR:-0}" -lt 1 ] || [ "${SVC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a subprocess-variable drive does not declare its own output, so its counts are not readings"; exit 2
fi
if [ "${SVC_VAR:-0}" -ge 1 ]; then
  echo "NO ANSWER: $SV_REV already carries the program the variable holds, so the fixture does not model the class"; exit 2
fi
if [ "${SV_VAR:-0}" -lt 1 ]; then
  echo "FAIL: the program a python script's subprocess variable holds is not on the task's PATH"; exit 1
fi
if [ "${SV_NOVAR:-0}" -ge 1 ]; then
  echo "FAIL: a subprocess variable no list is assigned to put a program on PATH - its emission moved"; exit 1
fi

# ---- ARM 70: the module files a rustc run's crate root names ---------------
# MEASURED on gstreamer 1.28.9 (configuration B, 2026-12-14, task drv
# `wc04xqpa`): meson runs `rustc ... ../libs/gst/helpers/ptp/main.rs`, whose
# `mod log;` (and `args`, `clock`) no edge declares; the task died `file not
# found for module`. Fixture: a crate root with `mod log;` and log.rs beside
# it, plus a `#[path]` module. Negative: a .rs file beside them that nothing
# names is not carried. rustc is a stand-in (`-t drv` runs nothing).
# Control: cb4dcff, the parent.
RM_REV=$(git -C "$REPO" rev-parse "${NN_RM_REV:-cb4dcff}") || exit 2
RM_DRV=${NN_RM_DRV:-$(b "git+file://$REPO?rev=$RM_REV#nix-ninja")}
RM_TASK=${NN_RM_TASK:-$(b "git+file://$REPO?rev=$RM_REV#nix-ninja-task")}
RS=$(px 'writeShellScriptBin "rustc" "exit 0"')
[ -x "$RS/bin/rustc" ] || { echo "NO ANSWER: the rustc stand-in did not build"; exit 2; }
S70=$D/rustmod; mkdir -p "$S70/source/src/ptp/sys" "$S70/source/build"
printf 'mod log;\n#[path = "sys/unix.rs"]\nmod clock;\nfn main() {}\n' > "$S70/source/src/ptp/main.rs"
printf 'pub fn log() {}\n' > "$S70/source/src/ptp/log.rs"
printf 'pub fn now() {}\n' > "$S70/source/src/ptp/sys/unix.rs"
printf 'pub fn unused() {}\n' > "$S70/source/src/ptp/unrelated.rs"
printf 'rule rustc\n  command = %s/bin/rustc --edition=2021 --crate-type bin --crate-name ptp_helper -o ptp-helper ../src/ptp/main.rs\nbuild ptp-helper: rustc ../src/ptp/main.rs\n' \
  "$RS" > "$S70/source/build/build.ninja"
rm_read() { # <driver> <task> <tag>: floor log path unrelated
  drive "$1" "$2" "$S70/source/build" ptp-helper > "$D/rustmod.$3.json" \
    || { echo "NO ANSWER: the rustc drive ($3) did not emit a derivation"; tail -3 "$S70/source/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/rustmod.$3.json" 'src/ptp/main.rs') $(carries_inputs "$D/rustmod.$3.json" 'src/ptp/log.rs') $(carries_inputs "$D/rustmod.$3.json" 'src/ptp/sys/unix.rs') $(carries_inputs "$D/rustmod.$3.json" 'unrelated.rs')"
}
RM_HERE=$(rm_read "$NN" "$TASK" here) || { echo "$RM_HERE"; exit 2; }
RM_CTL=$(rm_read "$RM_DRV" "$RM_TASK" ctl) || { echo "$RM_CTL"; exit 2; }
read -r RM_FLOOR RM_LOG RM_PATH RM_UNREL <<EOT
$RM_HERE
EOT
read -r RMC_FLOOR RMC_LOG RMC_PATH RMC_UNREL <<EOT
$RM_CTL
EOT
echo "rustc modules floor=$RM_FLOOR log=$RM_LOG path-attr=$RM_PATH unrelated=$RM_UNREL; control($RM_REV) floor=$RMC_FLOOR log=$RMC_LOG path-attr=$RMC_PATH unrelated=$RMC_UNREL"
if [ "${RM_FLOOR:-0}" -lt 1 ] || [ "${RMC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a rustc drive does not carry its own crate root, so its counts are not readings"; exit 2
fi
if [ "$((RMC_LOG + RMC_PATH))" -ge 1 ]; then
  echo "NO ANSWER: $RM_REV already carries the crate's module files, so the fixture does not model the class"; exit 2
fi
if [ "${RM_LOG:-0}" -lt 1 ] || [ "${RM_PATH:-0}" -lt 1 ]; then
  echo "FAIL: a rustc run does not carry the module files its crate root names"; exit 1
fi
if [ "${RM_UNREL:-0}" -ge 1 ]; then
  echo "FAIL: a rustc run carries a .rs file its crate never names - its emission moved"; exit 1
fi

# ---- ARM 71: PERL5LIB reaches a perl task and NO other ---------------------
# MEASURED on libpulseaudio 17.0 (configuration B, 2026-12-14, task drv
# `5k7gh4lb`): meson's `--internal exe` wrapper runs `<perl>/bin/perl
# ../man/xmltoman`, which died `Can't locate XML/Parser.pm`; perl5.42.3-
# XML-Parser is a native input and perl's hook exports it in PERL5LIB, absent
# from the task's env keys. The forward is COMMAND-SCOPED like arm 13: a
# compile in the same build must not gain the variable or its store path.
# Control: bf28acd, the parent.
PL_REV=$(git -C "$REPO" rev-parse "${NN_PL_REV:-bf28acd}") || exit 2
PL_DRV=${NN_PL_DRV:-$(b "git+file://$REPO?rev=$PL_REV#nix-ninja")}
PL_TASK=${NN_PL_TASK:-$(b "git+file://$REPO?rev=$PL_REV#nix-ninja-task")}
PERL=$(px perl)
[ -x "$PERL/bin/perl" ] || { echo "NO ANSWER: perl did not resolve for arm 71"; exit 2; }
mkdir -p "$D/perl5lib/lib/perl5/site_perl/XML"; printf 'package XML::Parser; 1;\n' > "$D/perl5lib/lib/perl5/site_perl/XML/Parser.pm"
PL_STORE=$(nix --extra-experimental-features "$FEAT" store add --name perl5lib-fixture "$D/perl5lib")
[ -n "$PL_STORE" ] || { echo "NO ANSWER: nix store add produced no path for arm 71"; exit 2; }
S71=$D/perl; mkdir -p "$S71/man" "$S71/src" "$S71/build"
printf 'use XML::Parser;\n' > "$S71/man/xmltoman"; printf '<x/>\n' > "$S71/man/pacmd.1.xml"
printf 'int f(void){return 0;}\n' > "$S71/src/a.c"
printf 'rule man\n  command = %s/bin/perl ../man/xmltoman $in > $out\nrule cc\n  command = gcc -c $in -o $out\nbuild pacmd.1: man ../man/pacmd.1.xml\nbuild a.o: cc ../src/a.c\n' \
  "$PERL" > "$S71/build/build.ninja"
pl_read() { # <driver> <task> <tag>: floor env src compile-ctl
  PERL5LIB="$PL_STORE/lib/perl5/site_perl" drive "$1" "$2" "$S71/build" pacmd.1 > "$D/perl.$3.json" \
    || { echo "NO ANSWER: the perl drive ($3) did not emit a derivation"; tail -3 "$S71/build/drive.err"; exit 2; }
  PERL5LIB="$PL_STORE/lib/perl5/site_perl" drive "$1" "$2" "$S71/build" a.o > "$D/perl-cc.$3.json" \
    || { echo "NO ANSWER: the compile drive ($3) did not emit a derivation"; tail -3 "$S71/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/perl.$3.json" 'pacmd.1') $(carries "$D/perl.$3.json" '"PERL5LIB"') $(carries "$D/perl.$3.json" "${PL_STORE##*/}") $(carries "$D/perl-cc.$3.json" 'PERL5LIB\|'"${PL_STORE##*/}")"
}
PL_HERE=$(pl_read "$NN" "$TASK" here) || { echo "$PL_HERE"; exit 2; }
PL_CTL=$(pl_read "$PL_DRV" "$PL_TASK" ctl) || { echo "$PL_CTL"; exit 2; }
read -r PL_FLOOR PL_ENV PL_SRC PL_CC <<EOT
$PL_HERE
EOT
read -r PLC_FLOOR PLC_ENV PLC_SRC PLC_CC <<EOT
$PL_CTL
EOT
echo "perl5lib floor=$PL_FLOOR env=$PL_ENV src=$PL_SRC compile=$PL_CC; control($PL_REV) floor=$PLC_FLOOR env=$PLC_ENV src=$PLC_SRC compile=$PLC_CC"
if [ "${PL_FLOOR:-0}" -lt 1 ] || [ "${PLC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a perl drive does not declare its own output, so its counts are not readings"; exit 2
fi
if [ "$((PLC_ENV + PLC_SRC))" -ge 1 ]; then
  echo "NO ANSWER: $PL_REV already forwards PERL5LIB, so the fixture does not model the class"; exit 2
fi
if [ "${PL_ENV:-0}" -lt 1 ] || [ "${PL_SRC:-0}" -lt 1 ]; then
  echo "FAIL: PERL5LIB (env=$PL_ENV) or its store path (src=$PL_SRC) did not reach the perl task"; exit 1
fi
if [ "${PL_CC:-0}" -ge 1 ]; then
  echo "FAIL: PERL5LIB reached a compile task, so the forward is not command-scoped - its emission moved"; exit 1
fi
# A compile that EMBEDS perl names perl's store path in its `-I` (vim's
# if_perl, weechat, irssi), so a substring match on `perl` handed it the key
# and re-keyed it. The forward is matched by a whole command token. Control:
# 010c3be, whose substring match carries the key into this compile.
PT_REV=$(git -C "$REPO" rev-parse "${NN_PT_REV:-010c3be}") || exit 2
PT_DRV=${NN_PT_DRV:-$(b "git+file://$REPO?rev=$PT_REV#nix-ninja")}
PT_TASK=${NN_PT_TASK:-$(b "git+file://$REPO?rev=$PT_REV#nix-ninja-task")}
S71B=$D/perlcc; mkdir -p "$S71B/src" "$S71B/build"; cp "$S71/src/a.c" "$S71B/src/a.c"
printf 'rule cc\n  command = gcc -I%s/lib/perl5 -c $in -o $out\nbuild a.o: cc ../src/a.c\n' "$PERL" > "$S71B/build/build.ninja"
pt_read() { # <driver> <task> <tag>: floor perl-embedding-compile
  PERL5LIB="$PL_STORE/lib/perl5/site_perl" drive "$1" "$2" "$S71B/build" a.o > "$D/perlcc.$3.json" \
    || { echo "NO ANSWER: the perl-embedding compile drive ($3) did not emit a derivation"; tail -3 "$S71B/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/perlcc.$3.json" 'a.o') $(carries "$D/perlcc.$3.json" 'PERL5LIB\|'"${PL_STORE##*/}")"
}
PT_HERE=$(pt_read "$NN" "$TASK" here) || { echo "$PT_HERE"; exit 2; }
PT_CTL=$(pt_read "$PT_DRV" "$PT_TASK" ctl) || { echo "$PT_CTL"; exit 2; }
read -r PT_FLOOR PT_CC <<EOT
$PT_HERE
EOT
read -r PTC_FLOOR PTC_CC <<EOT
$PT_CTL
EOT
echo "perl5lib token floor=$PT_FLOOR embed-compile=$PT_CC; control($PT_REV) floor=$PTC_FLOOR embed-compile=$PTC_CC"
if [ "${PT_FLOOR:-0}" -lt 1 ] || [ "${PTC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the perl-embedding compile does not declare its own output, so its count is not a reading"; exit 2
fi
if [ "${PTC_CC:-0}" -lt 1 ]; then
  echo "NO ANSWER: $PT_REV does not carry PERL5LIB into the perl-embedding compile, so the fixture does not model the class"; exit 2
fi
if [ "${PT_CC:-0}" -ge 1 ]; then
  echo "FAIL: PERL5LIB reached a compile that only names perl's store path - its emission moved"; exit 1
fi

# ---- ARM 72: a namespace package a python script imports -------------------
# MEASURED on libcamera (configuration B, 2026-12-14, task drv `vz6555d7`):
# `utils/codegen/ipc/parser.py` imports `mojo.public.tools.mojom.mojom_parser`,
# and none of `mojo/`, `mojo/public/`, `mojo/public/tools/` holds an
# `__init__.py`; the closure carried parser.py's siblings and not `mojo/`, and
# the task died `No module named 'mojo'`. Negative: a directory beside it that
# no module imports (no __init__.py) is not carried. Control: 86c1da8.
NS_REV=$(git -C "$REPO" rev-parse "${NN_NS_REV:-86c1da8}") || exit 2
NS_DRV=${NN_NS_DRV:-$(b "git+file://$REPO?rev=$NS_REV#nix-ninja")}
NS_TASK=${NN_NS_TASK:-$(b "git+file://$REPO?rev=$NS_REV#nix-ninja-task")}
S72=$D/nspkg; mkdir -p "$S72/src/ipc/mojo/public/tools/mojom" "$S72/src/ipc/mojo/public/tools/bindings" "$S72/src/ipc/tools/diagnosis" "$S72/src/ipc/data" "$S72/build"
printf 'import sys\nimport mojo.public.tools.mojom.mojom_parser as parser\nimport mojo.public.tools.bindings.mojom_bindings_generator as generator\nopen(sys.argv[1], "w").close()\n' > "$S72/src/ipc/parser.py"
# The bindings generator splices Chromium's `_GetDirAbove("mojo")/tools/diagnosis`
# for crbug_1001171 (libcamera task qbf4738g, after 8d0df40 carried `mojo/`).
printf 'import os\nimport sys\nsys.path.append(\n    os.path.join(_GetDirAbove("mojo"), "tools", "diagnosis"))\nimport crbug_1001171\n' > "$S72/src/ipc/mojo/public/tools/bindings/mojom_bindings_generator.py"
printf 'Z = 1\n' > "$S72/src/ipc/tools/diagnosis/crbug_1001171.py"
printf 'X = 1\n' > "$S72/src/ipc/mojo/public/tools/mojom/mojom_parser.py"
printf 'Y = 1\n' > "$S72/src/ipc/data/unrelated_data.py"
printf 'rule gen\n  command = %s/bin/python3 ../src/ipc/parser.py $out\nbuild core_mojom_module: gen ../src/ipc/parser.py\n' \
  "$PY3" > "$S72/build/build.ninja"
ns_read() { # <driver> <task> <tag>: floor mojom unrelated crbug
  drive "$1" "$2" "$S72/build" core_mojom_module > "$D/nspkg.$3.json" \
    || { echo "NO ANSWER: the namespace-package drive ($3) did not emit a derivation"; tail -3 "$S72/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/nspkg.$3.json" 'ipc/parser.py') $(carries_inputs "$D/nspkg.$3.json" 'mojom/mojom_parser.py') $(carries_inputs "$D/nspkg.$3.json" 'unrelated_data.py') $(carries_inputs "$D/nspkg.$3.json" 'crbug_1001171.py')"
}
NS_HERE=$(ns_read "$NN" "$TASK" here) || { echo "$NS_HERE"; exit 2; }
NS_CTL=$(ns_read "$NS_DRV" "$NS_TASK" ctl) || { echo "$NS_CTL"; exit 2; }
read -r NS_FLOOR NS_MOJOM NS_UNREL NS_CRBUG <<EOT
$NS_HERE
EOT
read -r NSC_FLOOR NSC_MOJOM NSC_UNREL NSC_CRBUG <<EOT
$NS_CTL
EOT
echo "namespace package floor=$NS_FLOOR mojom=$NS_MOJOM unrelated=$NS_UNREL crbug=$NS_CRBUG; control($NS_REV) floor=$NSC_FLOOR mojom=$NSC_MOJOM unrelated=$NSC_UNREL crbug=$NSC_CRBUG"
if [ "${NS_FLOOR:-0}" -lt 1 ] || [ "${NSC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a python drive does not carry its own script, so its counts are not readings"; exit 2
fi
if [ "${NSC_MOJOM:-0}" -ge 1 ]; then
  echo "NO ANSWER: $NS_REV already carries the namespace package, so the fixture does not model the class"; exit 2
fi
if [ "${NS_MOJOM:-0}" -lt 1 ]; then
  echo "FAIL: a namespace package a python script imports is not carried"; exit 1
fi
if [ "${NS_UNREL:-0}" -ge 1 ]; then
  echo "FAIL: a directory no module imports was carried - its emission moved"; exit 1
fi
if [ "${NS_CRBUG:-0}" -lt 1 ]; then
  echo "FAIL: the module a namespace import reaches is not read for its _GetDirAbove sys.path splice"; exit 1
fi

# ---- ARM 73: a path a cmake -P script hands to its own function -----------
# MEASURED on libaom 3.15.2 (configuration B, 2026-12-14, leaf `ish77qr9`):
# the aom.pc edge runs `cmake -DAOM_CONFIG_DIR=... -P pkg_config.cmake`, which
# calls `extract_version_string("${AOM_CONFIG_DIR}/config/aom_version.h" ..)`;
# util.cmake's `file(STRINGS)` reads the configure-written header, and the
# task died `cannot be read`. Negative: a composed path that is not on disk.
# Control: 4a6f4f3, the parent.
AP_REV=$(git -C "$REPO" rev-parse "${NN_AP_REV:-4a6f4f3}") || exit 2
AP_DRV=${NN_AP_DRV:-$(b "git+file://$REPO?rev=$AP_REV#nix-ninja")}
AP_TASK=${NN_AP_TASK:-$(b "git+file://$REPO?rev=$AP_REV#nix-ninja-task")}
S73=$D/aompc; mkdir -p "$S73/source/cmake" "$S73/source/build/config"
printf 'include("${AOM_ROOT}/cmake/util.cmake")\nextract_version_string("${AOM_CONFIG_DIR}/config/aom_version.h" aom_version)\ncheck_absent("${AOM_CONFIG_DIR}/config/absent_version.h")\nfile(WRITE "${AOM_CONFIG_DIR}/aom.pc" "${aom_version}")\n' > "$S73/source/cmake/pkg_config.cmake"
printf 'function(extract_version_string version_file out)\n  file(STRINGS "${version_file}" v REGEX "VERSION_STRING_NOSP")\nendfunction()\n' > "$S73/source/cmake/util.cmake"
printf '#define VERSION_STRING_NOSP "v3.15.2"\n' > "$S73/source/build/config/aom_version.h"
printf 'rule pc\n  command = cd %s && %s -DAOM_CONFIG_DIR=%s -DAOM_ROOT=%s -P %s/cmake/pkg_config.cmake\nbuild aom.pc: pc\n' \
  "$S73/source/build" "$CMAKE_BIN" "$S73/source/build" "$S73/source" "$S73/source" > "$S73/source/build/build.ninja"
ap_read() { # <driver> <task> <tag>: floor version absent
  drive "$1" "$2" "$S73/source/build" aom.pc > "$D/aompc.$3.json" \
    || { echo "NO ANSWER: the aom.pc drive ($3) did not emit a derivation"; tail -3 "$S73/source/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/aompc.$3.json" 'cmake/pkg_config.cmake') $(carries_inputs "$D/aompc.$3.json" 'config/aom_version.h') $(carries_inputs "$D/aompc.$3.json" 'absent_version.h')"
}
AP_HERE=$(ap_read "$NN" "$TASK" here) || { echo "$AP_HERE"; exit 2; }
AP_CTL=$(ap_read "$AP_DRV" "$AP_TASK" ctl) || { echo "$AP_CTL"; exit 2; }
read -r AP_FLOOR AP_VER AP_ABS <<EOT
$AP_HERE
EOT
read -r APC_FLOOR APC_VER APC_ABS <<EOT
$AP_CTL
EOT
echo "cmake function path floor=$AP_FLOOR version=$AP_VER absent=$AP_ABS; control($AP_REV) floor=$APC_FLOOR version=$APC_VER absent=$APC_ABS"
if [ "${AP_FLOOR:-0}" -lt 1 ] || [ "${APC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a cmake -P drive does not carry its own script, so its counts are not readings"; exit 2
fi
if [ "${APC_VER:-0}" -ge 1 ]; then
  echo "NO ANSWER: $AP_REV already carries the composed header, so the fixture does not model the class"; exit 2
fi
if [ "${AP_VER:-0}" -lt 1 ]; then
  echo "FAIL: a path a cmake -P script hands to its own function is not carried"; exit 1
fi
if [ "${AP_ABS:-0}" -ge 1 ]; then
  echo "FAIL: a composed path absent from disk was carried"; exit 1
fi

# ---- ARM 74: the directories a pickled argument climbs through -------------
# MEASURED on libcamera (configuration B, 2026-12-14, task drv `smrffjjv`):
# meson pickles `gen-gst-controls.py ...
# ../include/libcamera/../../src/libcamera/control_ids_core.yaml`; the yaml
# rode in as a declared input, `include/libcamera` held no input, and the
# kernel's physical `..` died `No such file or directory`. The pickle is
# written by python in the opcode shape of a meson ExecutableSerialisation.
# Negative: a second edge naming the same climb for a file it does not carry
# creates nothing. Control: 6f4152e, the parent.
CL_REV=$(git -C "$REPO" rev-parse "${NN_CL_REV:-6f4152e}") || exit 2
CL_DRV=${NN_CL_DRV:-$(b "git+file://$REPO?rev=$CL_REV#nix-ninja")}
CL_TASK=${NN_CL_TASK:-$(b "git+file://$REPO?rev=$CL_REV#nix-ninja-task")}
PYREAL=$(px python3)
[ -x "$PYREAL/bin/python3" ] || { echo "NO ANSWER: python3 did not resolve for arm 74"; exit 2; }
S74=$D/climb; mkdir -p "$S74/source/include/libcamera" "$S74/source/include/other" "$S74/source/src/libcamera" "$S74/source/build/meson-private"
printf 'controls: []\n' > "$S74/source/src/libcamera/control_ids_core.yaml"
printf 'controls: []\n' > "$S74/source/src/libcamera/other.yaml"
CL_SHA=11dbdd75be29f44fb5f05ec23022629e23599dea
CL_DAT=$S74/source/build/meson-private/meson_exe_gen-gst-controls.py_$CL_SHA.dat
CL_DAT2=$S74/source/build/meson-private/meson_exe_gen-other.py_$CL_SHA.dat
"$PYREAL/bin/python3" - "$CL_DAT" "$CL_DAT2" <<'PY' || { echo "NO ANSWER: the arm 74 pickle was not written"; exit 2; }
import pickle, sys, types
m = types.ModuleType("mesonbuild.utils.core")
class ExecutableSerialisation: pass
ExecutableSerialisation.__module__ = m.__name__
m.ExecutableSerialisation = ExecutableSerialisation
sys.modules[m.__name__] = m
for parent in ("mesonbuild", "mesonbuild.utils"):
    sys.modules.setdefault(parent, types.ModuleType(parent))
for path, arg in ((sys.argv[1], "../include/libcamera/../../src/libcamera/control_ids_core.yaml"),
                  (sys.argv[2], "../include/other/../../src/libcamera/not_carried.yaml")):
    e = ExecutableSerialisation()
    e.cmd_args = ["/src/gen-gst-controls.py", "--output", "out.cpp", arg]
    e.env = None
    open(path, "wb").write(pickle.dumps(e, protocol=4))
PY
printf 'rule gen\n  command = %s/bin/meson --internal exe --unpickle %s\nrule other\n  command = %s/bin/meson --internal exe --unpickle %s\nbuild gstlibcamera-controls.cpp: gen ../src/libcamera/control_ids_core.yaml\nbuild other.cpp: other ../src/libcamera/other.yaml\n' \
  "$MESON" "$CL_DAT" "$MESON" "$CL_DAT2" > "$S74/source/build/build.ninja"
cl_dirs() { # <json>: count of make-dir entries naming include/libcamera
  python3 -c "
import json,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
print(sum(v.get('env',{}).get('NIX_NINJA_MAKE_DIRS','').count('include/libcamera') for v in d.values()))"; }
cl_read() { # <driver> <task> <tag>: floor dirs other-dirs
  drive "$1" "$2" "$S74/source/build" gstlibcamera-controls.cpp > "$D/climb.$3.json" \
    || { echo "NO ANSWER: the pickled-climb drive ($3) did not emit a derivation"; tail -3 "$S74/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S74/source/build" other.cpp > "$D/climb-other.$3.json" \
    || { echo "NO ANSWER: the uncarried-climb drive ($3) did not emit a derivation"; tail -3 "$S74/source/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/climb.$3.json" 'control_ids_core.yaml') $(cl_dirs "$D/climb.$3.json") $(python3 -c "
import json,sys
try: d=json.load(open('$D/climb-other.$3.json'))
except Exception: print(0); sys.exit()
print(sum(v.get('env',{}).get('NIX_NINJA_MAKE_DIRS','').count('include/other') for v in d.values()))")"
}
CL_HERE=$(cl_read "$NN" "$TASK" here) || { echo "$CL_HERE"; exit 2; }
CL_CTL=$(cl_read "$CL_DRV" "$CL_TASK" ctl) || { echo "$CL_CTL"; exit 2; }
read -r CL_FLOOR CL_DIRS CL_OTHER <<EOT
$CL_HERE
EOT
read -r CLC_FLOOR CLC_DIRS CLC_OTHER <<EOT
$CL_CTL
EOT
echo "pickled climb floor=$CL_FLOOR dirs=$CL_DIRS uncarried=$CL_OTHER; control($CL_REV) floor=$CLC_FLOOR dirs=$CLC_DIRS uncarried=$CLC_OTHER"
if [ "${CL_FLOOR:-0}" -lt 1 ] || [ "${CLC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a pickled drive does not carry its declared yaml, so its counts are not readings"; exit 2
fi
if [ "${CLC_DIRS:-0}" -ge 1 ]; then
  echo "NO ANSWER: $CL_REV already creates the climbed directory, so the fixture does not model the class"; exit 2
fi
if [ "${CL_DIRS:-0}" -lt 1 ]; then
  echo "FAIL: the directory a pickled argument climbs through to a carried input is not created"; exit 1
fi
if [ "${CL_OTHER:-0}" -ge 1 ]; then
  echo "FAIL: a climb to a file the task does not carry created a directory - its emission moved"; exit 1
fi

# ---- ARM 75: the man tree a doxygen run writes undeclared -------------------
# MEASURED on editorconfig-core-c (configuration B, 2026-12-14, round 5):
# the html edge runs `doxygen <build>/doc/Doxyfile` (GENERATE_MAN = YES,
# MAN_EXTENSION = .3) from the source doc dir and declares only
# `doc/html/index.html`; install died `file INSTALL cannot find
# <build>/doc/man/man3`. Negative: the man1 edge declares its page under
# man/man1 and gains no tree. Control: 05c94e9, the parent.
DM_REV=$(git -C "$REPO" rev-parse "${NN_DM_REV:-05c94e9}") || exit 2
DM_DRV=${NN_DM_DRV:-$(b "git+file://$REPO?rev=$DM_REV#nix-ninja")}
DM_TASK=${NN_DM_TASK:-$(b "git+file://$REPO?rev=$DM_REV#nix-ninja-task")}
DOXY=$(px 'writeShellScriptBin "doxygen" "exit 0"')
S75=$D/doxyman; mkdir -p "$S75/source/doc" "$S75/source/build/doc"
for sec in 3 1; do
  printf 'OUTPUT_DIRECTORY = %s\nGENERATE_MAN = YES\nMAN_OUTPUT = man\nMAN_EXTENSION = .%s\nMAN_SUBDIR =\n' "$S75/source/build/doc" "$sec" > "$S75/source/build/doc/Doxyfile-$sec"
done
printf 'rule doxy\n  command = cd %s/doc && %s/bin/doxygen "%s/doc/$conf"\nbuild doc/html/index.html: doxy\n  conf = Doxyfile-3\nbuild doc/man/man1/editorconfig.1: doxy\n  conf = Doxyfile-1\n' \
  "$S75/source" "$DOXY" "$S75/source/build" > "$S75/source/build/build.ninja"
dm_outs() { python3 -c "
import json,sys
try: d=json.load(open('$1'))
except Exception: print(0); sys.exit()
print(sum(v.get('env',{}).get('NIX_NINJA_OUTPUTS','').count(':$2:') for v in d.values()))"; }
dm_read() { # <driver> <task> <tag>: floor man3 man1-tree
  drive "$1" "$2" "$S75/source/build" doc/html/index.html > "$D/doxyman.$3.json" \
    || { echo "NO ANSWER: the doxygen html drive ($3) did not emit a derivation"; tail -3 "$S75/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S75/source/build" doc/man/man1/editorconfig.1 > "$D/doxyman1.$3.json" \
    || { echo "NO ANSWER: the doxygen man1 drive ($3) did not emit a derivation"; tail -3 "$S75/source/build/drive.err"; exit 2; }
  echo "$(dm_outs "$D/doxyman.$3.json" doc/html/index.html) $(dm_outs "$D/doxyman.$3.json" doc/man/man3) $(dm_outs "$D/doxyman1.$3.json" doc/man/man1)"
}
DM_HERE=$(dm_read "$NN" "$TASK" here) || { echo "$DM_HERE"; exit 2; }
DM_CTL=$(dm_read "$DM_DRV" "$DM_TASK" ctl) || { echo "$DM_CTL"; exit 2; }
read -r DM_FLOOR DM_MAN3 DM_MAN1 <<EOT
$DM_HERE
EOT
read -r DMC_FLOOR DMC_MAN3 DMC_MAN1 <<EOT
$DM_CTL
EOT
echo "doxygen man floor=$DM_FLOOR man3=$DM_MAN3 man1-tree=$DM_MAN1; control($DM_REV) floor=$DMC_FLOOR man3=$DMC_MAN3 man1-tree=$DMC_MAN1"
if [ "${DM_FLOOR:-0}" -lt 1 ] || [ "${DMC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a doxygen drive does not declare its own index, so its counts are not readings"; exit 2
fi
if [ "${DMC_MAN3:-0}" -ge 1 ]; then
  echo "NO ANSWER: $DM_REV already declares the man tree, so the fixture does not model the class"; exit 2
fi
if [ "${DM_MAN3:-0}" -lt 1 ]; then
  echo "FAIL: the man tree a doxygen run writes is not declared"; exit 1
fi
if [ "${DM_MAN1:-0}" -ge 1 ]; then
  echo "FAIL: an edge declaring its own man page gained the man tree - its emission moved"; exit 1
fi

# ---- ARM 76: the tools a gresource manifest's preprocess options run -------
# MEASURED on greybird (configuration B, 2026-12-14, round 6): the theme's
# manifest asks for `preprocess="to-pixdata"`, glib-compile-resources execs
# gdk-pixbuf-pixdata by bare name, and the task died `gdk-pixbuf-pixdata is
# not in PATH` (leaf 4v7a04w3). The drive's PATH carries stand-ins for both
# tools, as the outer build's does. Subject: the preprocess edge's task PATH
# carries each tool's bin. Negative: an edge whose manifest names no
# preprocess option carries neither. Control: 75b0ca8, the parent.
# MEASURED next on greybird (round 7, task hkgabjd9): with the tool on PATH,
# gdk-pixbuf-pixdata died `Couldn't recognize the image file format` on an
# SVG asset, because GDK_PIXBUF_MODULE_FILE (exported by gdk-pixbuf's setup
# hook) never reached the task. Subject two: the preprocess edge carries the
# variable and its store path; the plain edge carries neither. Fixed at
# 92992db; the control stays 75b0ca8.
GP_REV=$(git -C "$REPO" rev-parse "${NN_GP_REV:-75b0ca8}") || exit 2
GP_DRV=${NN_GP_DRV:-$(b "git+file://$REPO?rev=$GP_REV#nix-ninja")}
GP_TASK=${NN_GP_TASK:-$(b "git+file://$REPO?rev=$GP_REV#nix-ninja-task")}
GP_PIX=$(px 'writeShellScriptBin "gdk-pixbuf-pixdata" "exit 0"')
GP_XML=$(px 'writeShellScriptBin "xmllint" "exit 0"')
[ -x "$GP_PIX/bin/gdk-pixbuf-pixdata" ] && [ -x "$GP_XML/bin/xmllint" ] \
  || { echo "NO ANSWER: a gresource preprocess stand-in did not build"; exit 2; }
mkdir -p "$D/pixcache"; printf '# loaders cache fixture\n' > "$D/pixcache/loaders.cache"
GP_CACHE=$(nix --extra-experimental-features "$FEAT" store add --name pixbuf-loaders-fixture "$D/pixcache")
[ -n "$GP_CACHE" ] || { echo "NO ANSWER: nix store add produced no path for arm 76"; exit 2; }
S76=$D/grespre; mkdir -p "$S76/src/assets" "$S76/build"
printf '<gresources><gresource prefix="/t"><file preprocess="to-pixdata">assets/a.png</file><file preprocess="xml-stripblanks">assets/b.ui</file></gresource></gresources>\n' > "$S76/src/theme.gresource.xml"
printf '<gresources><gresource prefix="/t"><file>assets/a.png</file></gresource></gresources>\n' > "$S76/src/plain.gresource.xml"
: > "$S76/src/assets/a.png"; : > "$S76/src/assets/b.ui"
cat > "$S76/build/build.ninja" <<EOF
rule gr
  command = $GCR/bin/glib-compile-resources --sourcedir=../src --target=\$out --generate-source \$in
build theme.c: gr ../src/theme.gresource.xml
build plain.c: gr ../src/plain.gresource.xml
EOF
gp_drive() { # <driver> <task> <target>
  ( cd "$S76/build" || exit 2
    PATH="$1/bin:$2/bin:$NIXP/bin:$CC/bin:$CU/bin:$BASH/bin:$PE/bin:$GR/bin:$GP_PIX/bin:$GP_XML/bin" \
    NIX_NINJA_TASK="$2/bin/nix-ninja-task" \
    NIX_CONFIG="experimental-features = $FEAT" \
    NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 \
    GDK_PIXBUF_MODULE_FILE="$GP_CACHE/loaders.cache" \
    "$1/bin/nix-ninja" -t drv "$3" 2>"$S76/build/drive.err"
  )
}
gp_read() { # <driver> <task> <tag>: floor pixdata xmllint plain-pixdata
  gp_drive "$1" "$2" theme.c > "$D/grespre.$3.json" \
    || { echo "NO ANSWER: the gresource preprocess drive ($3) did not emit a derivation"; tail -3 "$S76/build/drive.err"; exit 2; }
  gp_drive "$1" "$2" plain.c > "$D/grespre-plain.$3.json" \
    || { echo "NO ANSWER: the plain gresource drive ($3) did not emit a derivation"; tail -3 "$S76/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/grespre.$3.json" 'theme.gresource.xml') $(path_has "$D/grespre.$3.json" "$GP_PIX/bin") $(path_has "$D/grespre.$3.json" "$GP_XML/bin") $(path_has "$D/grespre-plain.$3.json" "$GP_PIX/bin") $(carries "$D/grespre.$3.json" "${GP_CACHE##*/}") $(carries "$D/grespre-plain.$3.json" 'GDK_PIXBUF_MODULE_FILE\|'"${GP_CACHE##*/}")"
}
GP_HERE=$(gp_read "$NN" "$TASK" here) || { echo "$GP_HERE"; exit 2; }
GP_CTL=$(gp_read "$GP_DRV" "$GP_TASK" ctl) || { echo "$GP_CTL"; exit 2; }
read -r GP_FLOOR GP_PIXN GP_XMLN GP_PLAIN GP_ENV GP_PLAINENV <<EOT
$GP_HERE
EOT
read -r GPC_FLOOR GPC_PIXN GPC_XMLN GPC_PLAIN GPC_ENV GPC_PLAINENV <<EOT
$GP_CTL
EOT
echo "gresource preprocess floor=$GP_FLOOR pixdata=$GP_PIXN xmllint=$GP_XMLN plain-pixdata=$GP_PLAIN loaders=$GP_ENV plain-loaders=$GP_PLAINENV; control($GP_REV) floor=$GPC_FLOOR pixdata=$GPC_PIXN xmllint=$GPC_XMLN plain-pixdata=$GPC_PLAIN loaders=$GPC_ENV plain-loaders=$GPC_PLAINENV"
if [ "${GP_FLOOR:-0}" -lt 1 ] || [ "${GPC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a gresource drive does not carry its own manifest, so its counts are not readings"; exit 2
fi
if [ "${GPC_PIXN:-0}" -ge 1 ] || [ "${GPC_XMLN:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GP_REV already puts the preprocess tools on PATH, so the fixture does not model the class"; exit 2
fi
if [ "${GP_PIXN:-0}" -lt 1 ] || [ "${GP_XMLN:-0}" -lt 1 ]; then
  echo "FAIL: a gresource manifest's preprocess tools are not on the task's PATH"; exit 1
fi
if [ "${GP_PLAIN:-0}" -ge 1 ]; then
  echo "FAIL: a manifest with no preprocess option put gdk-pixbuf-pixdata on PATH - its emission moved"; exit 1
fi
if [ "${GPC_ENV:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GP_REV already forwards the loaders cache, so the fixture does not model the class"; exit 2
fi
if [ "${GP_ENV:-0}" -lt 1 ]; then
  echo "FAIL: the pixbuf loaders cache did not reach the to-pixdata task"; exit 1
fi
if [ "${GP_PLAINENV:-0}" -ge 1 ]; then
  echo "FAIL: the pixbuf loaders cache reached a gresource task with no to-pixdata - its emission moved"; exit 1
fi

# ---- ARM 77: the size report a libsize.py run writes ------------------------
# MEASURED on pybind11 3.1.0 (configuration B, round 6, task g8chmw8h): the
# test module's link edge runs `tools/libsize.py <lib> <save>` POST_BUILD and
# declares only the module; a report already in the build dir reached the
# task read-only and the rewrite died `Errno 30`. Subject: the report is an
# output of the link edge, absolute and relative under its `cd`. Negative: a
# link with no libsize.py declares none. Control: 92992db, the parent.
LS_REV=$(git -C "$REPO" rev-parse "${NN_LS_REV:-92992db}") || exit 2
LS_DRV=${NN_LS_DRV:-$(b "git+file://$REPO?rev=$LS_REV#nix-ninja")}
LS_TASK=${NN_LS_TASK:-$(b "git+file://$REPO?rev=$LS_REV#nix-ninja-task")}
S77=$D/libsize; mkdir -p "$S77/src/tools" "$S77/build/tests"
: > "$S77/src/tools/libsize.py"; printf 'x\n' > "$S77/src/m.c"
printf '9579408\n' > "$S77/build/tests/sosize-m.so.txt"
printf 'rule ln\n  command = cp $in $out && cd %s/build/tests && %s/bin/python3 %s/src/tools/libsize.py %s/build/tests/m.so %s/build/tests/sosize-m.so.txt\nrule lnrel\n  command = cp $in $out && cd tests && %s/bin/python3 ../../src/tools/libsize.py r.so sosize-r.so.txt\nrule cp\n  command = cp $in $out\nbuild tests/m.so: ln ../src/m.c\nbuild tests/r.so: lnrel ../src/m.c\nbuild tests/n.so: cp ../src/m.c\n' \
  "$S77" "$PYS" "$S77" "$S77" "$S77" "$PYS" > "$S77/build/build.ninja"
ls_read() { # <driver> <task> <tag>: floor abs rel none
  drive "$1" "$2" "$S77/build" tests/m.so > "$D/libsize.$3.json" \
    || { echo "NO ANSWER: the libsize drive ($3) did not emit a derivation"; tail -3 "$S77/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S77/build" tests/r.so > "$D/libsize-rel.$3.json" \
    || { echo "NO ANSWER: the relative libsize drive ($3) did not emit a derivation"; tail -3 "$S77/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S77/build" tests/n.so > "$D/libsize-none.$3.json" \
    || { echo "NO ANSWER: the plain link drive ($3) did not emit a derivation"; tail -3 "$S77/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/libsize.$3.json" 'tests/m.so') $(carries_outputs "$D/libsize.$3.json" 'tests/sosize-m.so.txt') $(carries_outputs "$D/libsize-rel.$3.json" 'tests/sosize-r.so.txt') $(carries_outputs "$D/libsize-none.$3.json" 'sosize')"
}
LS_HERE=$(ls_read "$NN" "$TASK" here) || { echo "$LS_HERE"; exit 2; }
LS_CTL=$(ls_read "$LS_DRV" "$LS_TASK" ctl) || { echo "$LS_CTL"; exit 2; }
read -r LS_FLOOR LS_ABS LS_REL LS_NONE <<EOT
$LS_HERE
EOT
read -r LSC_FLOOR LSC_ABS LSC_REL LSC_NONE <<EOT
$LS_CTL
EOT
echo "libsize report floor=$LS_FLOOR abs=$LS_ABS rel=$LS_REL none=$LS_NONE; control($LS_REV) floor=$LSC_FLOOR abs=$LSC_ABS rel=$LSC_REL none=$LSC_NONE"
if [ "${LS_FLOOR:-0}" -lt 1 ] || [ "${LSC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a libsize drive does not declare its own module, so its counts are not readings"; exit 2
fi
if [ "$((LSC_ABS + LSC_REL))" -ge 1 ]; then
  echo "NO ANSWER: $LS_REV already declares the report, so the fixture does not model the class"; exit 2
fi
if [ "${LS_ABS:-0}" -lt 1 ] || [ "${LS_REL:-0}" -lt 1 ]; then
  echo "FAIL: the report a libsize.py run writes is not declared (abs=$LS_ABS rel=$LS_REL)"; exit 1
fi
if [ "${LS_NONE:-0}" -ge 1 ]; then
  echo "FAIL: a link that runs no libsize.py declared a report - its emission moved"; exit 1
fi

# ---- ARM 78: an include directory belongs to syncqt's edge alone ----------
# MEASURED on glslang 16.6.0 (configuration B, round 6; configure kept in
# scratch): the intrinsic-header edge declares one file under include/glslang
# and runs order-only after the library; the driver gave it the whole
# directory, the compile including the configure-written
# include/glslang/build_info.h deferred on it, and the cycle guard aborted.
# libcamera's two mojom edges each claimed include/libcamera (task pkzprwad,
# `Read-only file system`). Subject: the mojom edge declares no
# include/libcamera tree. The glslang compile's reading is a FLOOR, not a
# subject: a `-t drv` query never defers, so the control carries build_info.h
# too (measured: control compile-rc=0 build_info=1); glslang's witness is the
# B build (BUILT at c225b67). Control: 98cb908, the parent of 107d39e.
IT_REV=$(git -C "$REPO" rev-parse "${NN_IT_REV:-98cb908}") || exit 2
IT_DRV=${NN_IT_DRV:-$(b "git+file://$REPO?rev=$IT_REV#nix-ninja")}
IT_TASK=${NN_IT_TASK:-$(b "git+file://$REPO?rev=$IT_REV#nix-ninja-task")}
S78=$D/inctree; mkdir -p "$S78/src" "$S78/build/include/glslang" "$S78/build/include/libcamera/ipa"
printf '#define GLSLANG_VERSION_MAJOR 16\n' > "$S78/build/include/glslang/build_info.h"
printf '#include "glslang/build_info.h"\nint f(void){return GLSLANG_VERSION_MAJOR;}\n' > "$S78/src/ShaderLang.c"
printf 'x\n' > "$S78/src/core.mojom"
printf 'rule cc\n  command = gcc -I%s/build/include -c $in -o $out\nrule link\n  command = cp $in $out\nrule gen\n  command = cp $in $out\nbuild ShaderLang.o: cc ../src/ShaderLang.c\nbuild libglslang.so: link ShaderLang.o\nbuild include/glslang/glsl_intrinsic_header.h: gen ../src/core.mojom || libglslang.so\nbuild include/libcamera/ipa/core.mojom-module: gen ../src/core.mojom\nbuild include/libcamera/ipa/soft.mojom-module: gen ../src/core.mojom || include/libcamera/ipa/core.mojom-module\nbuild all: phony ShaderLang.o include/glslang/glsl_intrinsic_header.h include/libcamera/ipa/soft.mojom-module\n' \
  "$S78" > "$S78/build/build.ninja"
it_read() { # <driver> <task> <tag>: compile-rc build_info mojom-floor mojom-tree
  drive "$1" "$2" "$S78/build" ShaderLang.o > "$D/inctree-cc.$3.json"; rc=$?
  drive "$1" "$2" "$S78/build" include/libcamera/ipa/soft.mojom-module > "$D/inctree-mojom.$3.json" \
    || { echo "NO ANSWER: the mojom drive ($3) did not emit a derivation"; tail -3 "$S78/build/drive.err"; exit 2; }
  echo "$rc $(carries_inputs "$D/inctree-cc.$3.json" 'include/glslang/build_info.h') $(carries_outputs "$D/inctree-mojom.$3.json" 'include/libcamera/ipa/soft.mojom-module') $(carries_outputs "$D/inctree-mojom.$3.json" ':include/libcamera:')"
}
IT_HERE=$(it_read "$NN" "$TASK" here) || { echo "$IT_HERE"; exit 2; }
IT_CTL=$(it_read "$IT_DRV" "$IT_TASK" ctl) || { echo "$IT_CTL"; exit 2; }
read -r IT_RC IT_INFO IT_MFLOOR IT_MTREE <<EOT
$IT_HERE
EOT
read -r ITC_RC ITC_INFO ITC_MFLOOR ITC_MTREE <<EOT
$IT_CTL
EOT
echo "include tree compile-rc=$IT_RC build_info=$IT_INFO mojom-floor=$IT_MFLOOR mojom-tree=$IT_MTREE; control($IT_REV) compile-rc=$ITC_RC build_info=$ITC_INFO mojom-floor=$ITC_MFLOOR mojom-tree=$ITC_MTREE"
if [ "${IT_MFLOOR:-0}" -lt 1 ] || [ "${ITC_MFLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a mojom drive does not declare its own module, so its counts are not readings"; exit 2
fi
if [ "${ITC_MTREE:-0}" -lt 1 ]; then
  echo "NO ANSWER: $IT_REV does not declare the include/libcamera tree, so the fixture does not model the class"; exit 2
fi
if [ "${IT_MTREE:-0}" -ge 1 ]; then
  echo "FAIL: a non-syncqt edge still declares an include/<X> tree"; exit 1
fi
if [ "${IT_RC:-1}" -ne 0 ] || [ "${IT_INFO:-0}" -lt 1 ]; then
  echo "FAIL: the compile including the configure-written header did not emit it as an input (rc=$IT_RC build_info=$IT_INFO)"; exit 1
fi

# ---- ARM 79: the mojom files a pickled mojom parser run imports -----------
# MEASURED on libcamera 0.8.0 (configuration B, c225b67, task log
# bizg7a62): meson pickles `parser.py --output-root <build> --input-root
# <source> --mojoms ../include/libcamera/ipa/ipu3.mojom`; the mojom imports
# `include/libcamera/ipa/core.mojom`, which no edge declares, and the run
# died `does not exist in any of ['/build/source']`. Negative: a pickled
# parser run whose mojom imports nothing carries no core.mojom. Control:
# c225b67, the parent of 0a24cee.
MJ_REV=$(git -C "$REPO" rev-parse "${NN_MJ_REV:-c225b67}") || exit 2
MJ_DRV=${NN_MJ_DRV:-$(b "git+file://$REPO?rev=$MJ_REV#nix-ninja")}
MJ_TASK=${NN_MJ_TASK:-$(b "git+file://$REPO?rev=$MJ_REV#nix-ninja-task")}
S79=$D/mojom; mkdir -p "$S79/source/include/libcamera/ipa" "$S79/source/build/meson-private"
printf 'module ipa;\n' > "$S79/source/include/libcamera/ipa/core.mojom"
printf 'module ipa.ipu3;\nimport "include/libcamera/ipa/core.mojom";\n' > "$S79/source/include/libcamera/ipa/ipu3.mojom"
printf 'module ipa.lone;\n' > "$S79/source/include/libcamera/ipa/lone.mojom"
MJ_DAT=$S79/source/build/meson-private/meson_exe_parser.py_746df2bc7892440e91e3510b0145da884185bf6f.dat
MJ_DAT2=$S79/source/build/meson-private/meson_exe_parser.py_c26e8fcd84e5b09d1f17d2dca48aed9ddcfb7944.dat
"$PYREAL/bin/python3" - "$MJ_DAT" "$MJ_DAT2" "$S79/source" <<'PY' || { echo "NO ANSWER: the arm 79 pickle was not written"; exit 2; }
import pickle, sys, types
m = types.ModuleType("mesonbuild.utils.core")
class ExecutableSerialisation: pass
ExecutableSerialisation.__module__ = m.__name__
m.ExecutableSerialisation = ExecutableSerialisation
sys.modules[m.__name__] = m
for parent in ("mesonbuild", "mesonbuild.utils"):
    sys.modules.setdefault(parent, types.ModuleType(parent))
src = sys.argv[3]
for path, mj in ((sys.argv[1], "ipu3"), (sys.argv[2], "lone")):
    e = ExecutableSerialisation()
    e.cmd_args = [src + "/utils/codegen/ipc/parser.py", "--output-root", src + "/build",
                  "--input-root", src, "--mojoms", "../include/libcamera/ipa/%s.mojom" % mj]
    e.env = None
    open(path, "wb").write(pickle.dumps(e, protocol=4))
PY
printf 'rule p1\n  command = %s/bin/meson --internal exe --unpickle %s\nrule p2\n  command = %s/bin/meson --internal exe --unpickle %s\nbuild include/libcamera/ipa/ipu3.mojom-module: p1 ../include/libcamera/ipa/ipu3.mojom\nbuild include/libcamera/ipa/lone.mojom-module: p2 ../include/libcamera/ipa/lone.mojom\n' \
  "$MESON" "$MJ_DAT" "$MESON" "$MJ_DAT2" > "$S79/source/build/build.ninja"
mj_read() { # <driver> <task> <tag>: floor core lone-core
  drive "$1" "$2" "$S79/source/build" include/libcamera/ipa/ipu3.mojom-module > "$D/mojom.$3.json" \
    || { echo "NO ANSWER: the mojom drive ($3) did not emit a derivation"; tail -3 "$S79/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S79/source/build" include/libcamera/ipa/lone.mojom-module > "$D/mojom-lone.$3.json" \
    || { echo "NO ANSWER: the lone mojom drive ($3) did not emit a derivation"; tail -3 "$S79/source/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/mojom.$3.json" 'ipa/ipu3.mojom:') $(carries_inputs "$D/mojom.$3.json" 'ipa/core.mojom:') $(carries_inputs "$D/mojom-lone.$3.json" 'ipa/core.mojom:')"
}
MJ_HERE=$(mj_read "$NN" "$TASK" here) || { echo "$MJ_HERE"; exit 2; }
MJ_CTL=$(mj_read "$MJ_DRV" "$MJ_TASK" ctl) || { echo "$MJ_CTL"; exit 2; }
read -r MJ_FLOOR MJ_CORE MJ_LONE <<EOT
$MJ_HERE
EOT
read -r MJC_FLOOR MJC_CORE MJC_LONE <<EOT
$MJ_CTL
EOT
echo "mojom import floor=$MJ_FLOOR core=$MJ_CORE lone-core=$MJ_LONE; control($MJ_REV) floor=$MJC_FLOOR core=$MJC_CORE lone-core=$MJC_LONE"
if [ "${MJ_FLOOR:-0}" -lt 1 ] || [ "${MJC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a mojom drive does not carry its own mojom, so its counts are not readings"; exit 2
fi
if [ "${MJC_CORE:-0}" -ge 1 ]; then
  echo "NO ANSWER: $MJ_REV already carries the imported mojom, so the fixture does not model the class"; exit 2
fi
if [ "${MJ_CORE:-0}" -lt 1 ]; then
  echo "FAIL: the mojom a pickled parser run imports is not carried"; exit 1
fi
if [ "${MJ_LONE:-0}" -ge 1 ]; then
  echo "FAIL: a parser run whose mojom imports nothing carried core.mojom - its emission moved"; exit 1
fi

# ---- ARM 82: the preprocessor a pycparser script runs ----------------------
# MEASURED on mesa 26.3.2 (B, task `14gzdbzd`): `python3 ../src/etnaviv/hwdb/
# hwdb.h.py --output src/etnaviv/hwdb/hwdb.h <headers>` runs pycparser's
# `parse_file(..., use_cpp=True)`, which execs `cpp` (or a literal `cpp_path`)
# by bare name, and the task died `Unable to invoke 'cpp'` over `[Errno 2] No
# such file or directory: 'cpp'`: the command names only python, so no
# compiler rode. Fixed in f20c18a (`pycparser_cpp_program`, called from
# `script_bare_programs`'s `.py` arm; the wiring is the bare-name loop in
# `build_task_derivation`). The script body here is the unit test's, the
# measured import and call verbatim. The tool never runs: `-t drv` parses
# argv and reads the script.
# `cpp` RESOLVES ON THE DRIVE'S OWN PATH: the drive PATH carries `$CC/bin`
# (the gcc wrapper), whose `bin/cpp` is a regular file (verified in this
# store), and no earlier entry carries one, so no DRIVE_EXTRA_PATH is needed
# and the store path the fix pushes is the wrapper itself, the way arm 34's
# orig-cc is read off a real wrapper rather than assumed.
# Subject: the wrapper's bin is a whole element of the emitted PATH AND the
# wrapper is in `inputs.srcs` - both halves, the arm-7 lesson: a fix that
# supplies one without the other still fails at run time. Floor: the declared
# header operand, carried whatever the reader does. Fixture control: the same
# script with `use_cpp` removed runs no preprocessor, so its task must gain
# neither half. Control: 93b298c, before f20c18a (the series6 branch's
# first fix commit), where `pycparser_cpp_program` does not exist.
S82=$D/hwdb; mkdir -p "$S82/build/src/etnaviv/hwdb" "$S82/src/etnaviv/hwdb/amlogic"
: > "$S82/src/etnaviv/hwdb/amlogic/gc_feature_database.h"
cat > "$S82/src/etnaviv/hwdb/hwdb.h.py" <<'PYEOF'
from pycparser import parse_file, c_ast
ast = parse_file(self.filename, use_cpp=True, cpp_args=['-E', r'-I./utils/fake_libc_include', '-DgctUINT32=unsigned int', '-DgctINT=int'])
PYEOF
cat > "$S82/src/etnaviv/hwdb/hwdb_plain.h.py" <<'PYEOF'
from pycparser import parse_file, c_ast
ast = parse_file(self.filename, cpp_args=['-E', r'-I./utils/fake_libc_include', '-DgctUINT32=unsigned int', '-DgctINT=int'])
PYEOF
cat > "$S82/build/build.ninja" <<EOF
rule hwdb
  command = $PYREAL/bin/python3 $S82/src/etnaviv/hwdb/hwdb.h.py --output \$out ../src/etnaviv/hwdb/amlogic/gc_feature_database.h
rule hwdbplain
  command = $PYREAL/bin/python3 $S82/src/etnaviv/hwdb/hwdb_plain.h.py --output \$out ../src/etnaviv/hwdb/amlogic/gc_feature_database.h
build src/etnaviv/hwdb/hwdb.h: hwdb ../src/etnaviv/hwdb/amlogic/gc_feature_database.h
build src/etnaviv/hwdb/hwdb_plain.h: hwdbplain ../src/etnaviv/hwdb/amlogic/gc_feature_database.h
EOF
hwdb_read() { # <driver> <task> <tag>: floor cc-path cc-srcs plain-path plain-srcs
  drive "$1" "$2" "$S82/build" src/etnaviv/hwdb/hwdb.h > "$D/hwdb.$3.json" \
    || { echo "NO ANSWER: the pycparser drive ($3) did not emit a derivation"; tail -3 "$S82/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S82/build" src/etnaviv/hwdb/hwdb_plain.h > "$D/hwdb-plain.$3.json" \
    || { echo "NO ANSWER: the no-use_cpp drive ($3) did not emit a derivation"; tail -3 "$S82/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/hwdb.$3.json" 'gc_feature_database.h') $(path_has "$D/hwdb.$3.json" "$CC/bin") $(srcs_has "$D/hwdb.$3.json" "$CC") $(path_has "$D/hwdb-plain.$3.json" "$CC/bin") $(srcs_has "$D/hwdb-plain.$3.json" "$CC")"
}
HWDB_HERE=$(hwdb_read "$NN" "$TASK" here) || { echo "$HWDB_HERE"; exit 2; }
HWDB_CTL=$(hwdb_read "$SR6_DRV" "$SR6_TASK" ctl) || { echo "$HWDB_CTL"; exit 2; }
read -r HW_FLOOR HW_PATH HW_SRCS HW_PLAINPATH HW_PLAINSRCS <<EOT
$HWDB_HERE
EOT
read -r HWC_FLOOR HWC_PATH HWC_SRCS HWC_PLAINPATH HWC_PLAINSRCS <<EOT
$HWDB_CTL
EOT
echo "pycparser floor=$HW_FLOOR wrapper-bin-on-PATH=$HW_PATH wrapper-in-srcs=$HW_SRCS no-use_cpp path=$HW_PLAINPATH srcs=$HW_PLAINSRCS; control($SR6_REV) floor=$HWC_FLOOR path=$HWC_PATH srcs=$HWC_SRCS plain=$HWC_PLAINPATH/$HWC_PLAINSRCS"
if [ "${HW_FLOOR:-0}" -lt 1 ] || [ "${HWC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a pycparser drive does not carry its own declared header, so its counts are not readings"; exit 2
fi
if [ "${HWC_PATH:-0}" -ge 1 ] || [ "${HWC_SRCS:-0}" -ge 1 ]; then
  echo "NO ANSWER: $SR6_REV already puts the wrapper on the pycparser task, so the fixture does not model the class"; exit 2
fi
if [ "${HW_PATH:-0}" -lt 1 ] || [ "${HW_SRCS:-0}" -lt 1 ]; then
  echo "FAIL: the preprocessor a pycparser use_cpp=True run needs did not reach the task (PATH=$HW_PATH srcs=$HW_SRCS) - the task will die Unable to invoke 'cpp'"
  exit 1
fi
if [ "${HW_PLAINPATH:-0}" -ge 1 ] || [ "${HW_PLAINSRCS:-0}" -ge 1 ]; then
  echo "FAIL: a pycparser run without use_cpp=True carried the preprocessor - its emission moved"
  exit 1
fi

# ---- ARM 83: the public headers NetworkManager's property-info generator ---
# MEASURED on NetworkManager 1.58.1 (B, task `wzx77ipa`): `tools/
# generate-docs-nm-property-infos.py nmcli <out.xml> <gir>
# ../src/libnm-core-impl/nm-setting-<x>.c ...` opens the public header beside
# each setting source it is handed (`get_setting_names`), and the nmcli docs
# task died `Can not open header file`. Fixed in a86a01a
# (`nm_property_infos_headers`, resolved by `cwd_named_referenced_paths` in
# `new_task`). `nm-setting-ip-config` is a base class and opens none. The
# script is an empty stub: the trigger is the argv suffix. No `cd` prologue,
# so the reader resolves against the build dir and the emitted spelling is
# the climb the unit test's, `../src/libnm-core-public/<base>.h`.
# Subjects: bond.h and vpn.h reach NIX_NINJA_INPUTS. Controls: ip-config's
# header EXISTS on disk but is not read (0 here); a source whose header is
# absent from disk (`nm-setting-missing.c`) names nothing (0 here). Control:
# 93b298c, before a86a01a, where the reader does not exist. Floors:
# the declared sources, argv operands carried both sides.
S83=$D/nmprop; mkdir -p "$S83/build" "$S83/src/libnm-core-impl" "$S83/src/libnm-core-public" "$S83/tools"
: > "$S83/tools/generate-docs-nm-property-infos.py"
for f in nm-setting-bond.c nm-setting-ip-config.c nm-setting-vpn.c nm-setting-missing.c; do
  : > "$S83/src/libnm-core-impl/$f"
done
: > "$S83/src/libnm-core-public/nm-setting-bond.h"
: > "$S83/src/libnm-core-public/nm-setting-vpn.h"
: > "$S83/src/libnm-core-public/nm-setting-ip-config.h"
cat > "$S83/build/build.ninja" <<EOF
rule nmprop
  command = $PYREAL/bin/python3 $S83/tools/generate-docs-nm-property-infos.py nmcli \$out src/libnm-client-impl/NM-1.0.gir ../src/libnm-core-impl/nm-setting-bond.c ../src/libnm-core-impl/nm-setting-ip-config.c ../src/libnm-core-impl/nm-setting-vpn.c ../src/libnm-core-impl/nm-setting-missing.c
build src/libnm-client-impl/nm-property-infos-nmcli.xml: nmprop ../src/libnm-core-impl/nm-setting-bond.c ../src/libnm-core-impl/nm-setting-ip-config.c ../src/libnm-core-impl/nm-setting-vpn.c ../src/libnm-core-impl/nm-setting-missing.c
EOF
nmprop_read() { # <driver> <task> <tag>: floor bond vpn ipconfig missing
  drive "$1" "$2" "$S83/build" src/libnm-client-impl/nm-property-infos-nmcli.xml > "$D/nmprop.$3.json" \
    || { echo "NO ANSWER: the nm property-infos drive ($3) did not emit a derivation"; tail -3 "$S83/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/nmprop.$3.json" 'libnm-core-impl/nm-setting-bond.c') $(carries_inputs "$D/nmprop.$3.json" 'libnm-core-public/nm-setting-bond.h') $(carries_inputs "$D/nmprop.$3.json" 'libnm-core-public/nm-setting-vpn.h') $(carries_inputs "$D/nmprop.$3.json" 'libnm-core-public/nm-setting-ip-config.h') $(carries_inputs "$D/nmprop.$3.json" 'libnm-core-public/nm-setting-missing.h')"
}
NMP_HERE=$(nmprop_read "$NN" "$TASK" here) || { echo "$NMP_HERE"; exit 2; }
NMP_CTL=$(nmprop_read "$SR6_DRV" "$SR6_TASK" ctl) || { echo "$NMP_CTL"; exit 2; }
read -r NMP_FLOOR NMP_BOND NMP_VPN NMP_IPC NMP_MISS <<EOT
$NMP_HERE
EOT
read -r NMPC_FLOOR NMPC_BOND NMPC_VPN NMPC_IPC NMPC_MISS <<EOT
$NMP_CTL
EOT
echo "nm property-infos floor=$NMP_FLOOR bond.h=$NMP_BOND vpn.h=$NMP_VPN ip-config.h=$NMP_IPC missing.h=$NMP_MISS; control($SR6_REV) floor=$NMPC_FLOOR bond=$NMPC_BOND vpn=$NMPC_VPN ip-config=$NMPC_IPC missing=$NMPC_MISS"
if [ "${NMP_FLOOR:-0}" -lt 1 ] || [ "${NMPC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: an nm property-infos drive does not carry its own declared sources, so its counts are not readings"; exit 2
fi
if [ "${NMPC_BOND:-0}" -ge 1 ] || [ "${NMPC_VPN:-0}" -ge 1 ]; then
  echo "NO ANSWER: $SR6_REV already carries the property-info headers, so the fixture does not model the class"; exit 2
fi
if [ "${NMP_BOND:-0}" -lt 1 ] || [ "${NMP_VPN:-0}" -lt 1 ]; then
  echo "FAIL: a public header beside a setting source did not reach the emitted derivation (bond.h=$NMP_BOND vpn.h=$NMP_VPN) - the generator will die Can not open header file"
  exit 1
fi
if [ "${NMPC_IPC:-0}" -ge 1 ] || [ "${NMPC_MISS:-0}" -ge 1 ]; then
  echo "FAIL: a control drive carried a header the reader's class excludes (ip-config=$NMPC_IPC missing=$NMPC_MISS), so the fixture does not model the class"
  exit 1
fi
if [ "${NMP_IPC:-0}" -ge 1 ] || [ "${NMP_MISS:-0}" -ge 1 ]; then
  echo "FAIL: the property-info reader carried a header the generator never opens (ip-config=$NMP_IPC missing=$NMP_MISS) - its emission moved"
  exit 1
fi

# ---- ARM 84: the export list gen_dynamic_list.py writes, and its refusal ---
# MEASURED on compiler-rt 21.1.8 (B): `add_sanitizer_rt_symbols` runs
# `gen_dynamic_list.py ... -o <list>` on an edge declaring only its
# `.syms-stamp`, the list stayed in the task's sandbox and the install died
# `file INSTALL cannot find ".../lib/linux/libclang_rt.ubsan_standalone-
# x86_64.a.syms"`. Fixed in 42bd5a3 (`gen_dynamic_list_writes_checked`,
# chained in `undeclared_outputs`, refused in `undeclared_output_refusal`).
# The argv is the unit test's, cut to one source and the real store tools.
# Subject: the list reaches NIX_NINJA_OUTPUTS as the build dir names it.
# Floor: the stamp. Negative: a plain touch edge declares nothing extra.
# Refusal: the same script with NO `-o` names a write the reader cannot
# read, and the drive must FAIL with the refusal text, read from the drive's
# stderr the way arm 28 reads its refusal. Control: 93b298c, before
# 42bd5a3, where the reader does not exist and the same edge emits without
# the list.
S84=$D/gendyn; mkdir -p "$S84/build/lib/msan" "$S84/build/lib/linux" "$S84/src/sanitizer_common/scripts"
: > "$S84/src/sanitizer_common/scripts/gen_dynamic_list.py"
: > "$S84/build/lib/linux/libclang_rt.msan_cxx-x86_64.a"
cat > "$S84/build/build.ninja" <<EOF
rule gendyn
  command = cd $S84/build/lib/msan && $PYREAL/bin/python3 $S84/src/sanitizer_common/scripts/gen_dynamic_list.py --extra msan.syms.extra $S84/build/lib/linux/libclang_rt.msan_cxx-x86_64.a --nm-executable $CC/bin/nm -o $S84/build/lib/linux/libclang_rt.msan_cxx-x86_64.a.syms && $CMAKE_BIN -E touch \$out
rule plain
  command = $CMAKE_BIN -E touch \$out
build lib/msan/clang_rt.msan_cxx-x86_64.syms-stamp: gendyn lib/linux/libclang_rt.msan_cxx-x86_64.a
build none-stamp: plain
EOF
gendyn_read() { # <driver> <task> <tag>: floor list plain
  drive "$1" "$2" "$S84/build" lib/msan/clang_rt.msan_cxx-x86_64.syms-stamp > "$D/gendyn.$3.json" \
    || { echo "NO ANSWER: the gen_dynamic_list drive ($3) did not emit a derivation"; tail -3 "$S84/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S84/build" none-stamp > "$D/gendyn-plain.$3.json" \
    || { echo "NO ANSWER: the plain stamp drive ($3) did not emit a derivation"; tail -3 "$S84/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/gendyn.$3.json" 'clang_rt.msan_cxx-x86_64.syms-stamp') $(carries_outputs "$D/gendyn.$3.json" 'lib/linux/libclang_rt.msan_cxx-x86_64.a.syms') $(carries_outputs "$D/gendyn-plain.$3.json" 'syms')"
}
GDY_HERE=$(gendyn_read "$NN" "$TASK" here) || { echo "$GDY_HERE"; exit 2; }
GDY_CTL=$(gendyn_read "$SR6_DRV" "$SR6_TASK" ctl) || { echo "$GDY_CTL"; exit 2; }
read -r GDY_FLOOR GDY_LIST GDY_PLAIN <<EOT
$GDY_HERE
EOT
read -r GDYC_FLOOR GDYC_LIST GDYC_PLAIN <<EOT
$GDY_CTL
EOT
# THE REFUSAL HALF: same script, no -o. A second tree, so its drive.err does
# not clobber the subject's.
S84B=$D/gendynno; mkdir -p "$S84B/build/lib/msan" "$S84B/build/lib/linux" "$S84B/src/sanitizer_common/scripts"
: > "$S84B/src/sanitizer_common/scripts/gen_dynamic_list.py"
: > "$S84B/build/lib/linux/libclang_rt.msan_cxx-x86_64.a"
cat > "$S84B/build/build.ninja" <<EOF
rule gendynno
  command = cd $S84B/build/lib/msan && $PYREAL/bin/python3 $S84B/src/sanitizer_common/scripts/gen_dynamic_list.py --extra msan.syms.extra $S84B/build/lib/linux/libclang_rt.msan_cxx-x86_64.a --nm-executable $CC/bin/nm && $CMAKE_BIN -E touch \$out
build lib/msan/clang_rt.msan_cxx-x86_64.syms-stamp: gendynno lib/linux/libclang_rt.msan_cxx-x86_64.a
EOF
GDY_REFUSED=0
GDY_NOANS=0
if drive "$NN" "$TASK" "$S84B/build" lib/msan/clang_rt.msan_cxx-x86_64.syms-stamp > "$D/gendynno.json"; then
  GDY_REFUSED=0
else
  if command grep -q 'refused command:.*gen_dynamic_list\|writes the export list named by -o' "$S84B/build/drive.err"; then
    GDY_REFUSED=1
  else
    GDY_NOANS=1
  fi
fi
echo "gen_dynamic_list floor=$GDY_FLOOR list=$GDY_LIST plain=$GDY_PLAIN refused-no-o=$GDY_REFUSED; control($SR6_REV) floor=$GDYC_FLOOR list=$GDYC_LIST plain=$GDYC_PLAIN"
if [ "${GDY_FLOOR:-0}" -lt 1 ] || [ "${GDYC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a gen_dynamic_list drive does not declare its own stamp, so its counts are not readings"; exit 2
fi
if [ "${GDYC_LIST:-0}" -ge 1 ]; then
  echo "NO ANSWER: $SR6_REV already declares the export list, so the fixture does not model the class"; exit 2
fi
if [ "${GDY_LIST:-0}" -lt 1 ]; then
  echo "FAIL: the export list gen_dynamic_list.py writes is not declared - the install will die file INSTALL cannot find"
  exit 1
fi
if [ "${GDY_PLAIN:-0}" -ge 1 ]; then
  echo "FAIL: an edge running no gen_dynamic_list.py declared a syms report - its emission moved"; exit 1
fi
if [ "${GDY_REFUSED:-0}" -lt 1 ]; then
  if [ "${GDY_NOANS:-0}" -ge 1 ]; then
    echo "NO ANSWER: the no -o drive failed for another reason, so its failure is not the refusal"; tail -3 "$S84B/build/drive.err"; exit 2
  fi
  echo "FAIL: a gen_dynamic_list.py run naming no -o was emitted, not refused"; exit 1
fi

# ---- ARM 85: the header update_build_version.py writes ---------------------
# MEASURED on shaderc 2026.1 (B, task `0xhmh2ha`): `update_build_version.py
# <shaderc> <spirv-tools> <glslang> <output>` runs from an add_custom_target
# whose only declared output is the phony `CMakeFiles/build-version`, the
# header stayed in the task's sandbox and glslc's `main.cc` died
# `build-version.inc: No such file or directory`. Fixed in ead7c28
# (`update_build_version_writes`, chained in `undeclared_outputs`): the
# header is the run's LAST argument. Subject: it reaches
# NIX_NINJA_OUTPUTS as the build dir names it. Floor: the phony stamp.
# Negative: a command running no such script declares nothing extra.
# Control: 93b298c, before ead7c28, where the reader does not exist.
S85=$D/buildver; mkdir -p "$S85/build/CMakeFiles" "$S85/src/utils"
: > "$S85/src/utils/update_build_version.py"
cat > "$S85/build/build.ninja" <<EOF
rule buildver
  command = cd $S85/build && $PYREAL/bin/python3 $S85/src/utils/update_build_version.py dummy dummy dummy $S85/build/build-version.inc
rule plain
  command = $CMAKE_BIN -E touch \$out
build CMakeFiles/build-version: buildver
build CMakeFiles/plain-stamp: plain
EOF
bldver_read() { # <driver> <task> <tag>: floor header plain
  drive "$1" "$2" "$S85/build" CMakeFiles/build-version > "$D/buildver.$3.json" \
    || { echo "NO ANSWER: the update_build_version drive ($3) did not emit a derivation"; tail -3 "$S85/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S85/build" CMakeFiles/plain-stamp > "$D/buildver-plain.$3.json" \
    || { echo "NO ANSWER: the plain stamp drive ($3) did not emit a derivation"; tail -3 "$S85/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/buildver.$3.json" 'CMakeFiles/build-version') $(carries_outputs "$D/buildver.$3.json" 'build-version.inc') $(carries_outputs "$D/buildver-plain.$3.json" 'build-version.inc')"
}
BV_HERE=$(bldver_read "$NN" "$TASK" here) || { echo "$BV_HERE"; exit 2; }
BV_CTL=$(bldver_read "$SR6_DRV" "$SR6_TASK" ctl) || { echo "$BV_CTL"; exit 2; }
read -r BV_FLOOR BV_HDR BV_PLAIN <<EOT
$BV_HERE
EOT
read -r BVC_FLOOR BVC_HDR BVC_PLAIN <<EOT
$BV_CTL
EOT
echo "update_build_version floor=$BV_FLOOR header=$BV_HDR plain=$BV_PLAIN; control($SR6_REV) floor=$BVC_FLOOR header=$BVC_HDR plain=$BVC_PLAIN"
if [ "${BV_FLOOR:-0}" -lt 1 ] || [ "${BVC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: an update_build_version drive does not declare its own stamp, so its counts are not readings"; exit 2
fi
if [ "${BVC_HDR:-0}" -ge 1 ]; then
  echo "NO ANSWER: $SR6_REV already declares the build-version header, so the fixture does not model the class"; exit 2
fi
if [ "${BV_HDR:-0}" -lt 1 ]; then
  echo "FAIL: the header update_build_version.py writes is not declared - glslc will die build-version.inc: No such file or directory"
  exit 1
fi
if [ "${BV_PLAIN:-0}" -ge 1 ]; then
  echo "FAIL: a command running no update_build_version.py declared a build-version header - its emission moved"; exit 1
fi

# ---- ARM 86: a quoted assignment's second word is not the program ----------
# MEASURED on pipewire 1.6.12 (B): meson wraps the doc edge in `env ...
# 'LIBPIPEWIRE_MODULES=<ul><li>\ref page_module_access "..."</li></ul>' ...
# <program>`, and the quoted assignment's second word was resolved as the
# program (`Failed to find LIBPIPEWIRE_MODULES=<ul><li>\ref`). Fixed in
# 8eb475d (`command_argv` steps over a quoted assignment as one word,
# whatever it holds). The argv is the unit test's, cut to two quoted values,
# the program a stub under the build root named by absolute path (the arm-21
# layout: a stub beside the build root breaks program resolution, and the
# absolute path is carried as an input only when it exists, which is what
# makes the emission tolerate it).
# Subject: the drive EMITS, naming the program. Control: 93b298c, the parent
# of 8eb475d, where the same drive FAILS with `Failed to find
# LIBPIPEWIRE_MODULES=<ul><li>\ref` - a control that emits means the fixture
# does not model the class.
S86=$D/pwdoc; mkdir -p "$S86/build/doc"
printf '#!/bin/sh\nexit 0\n' > "$S86/build/doc/input-filter-md.py"; chmod +x "$S86/build/doc/input-filter-md.py"
mkdir -p "$S86/doc"; : > "$S86/doc/tree.dox"
cat > "$S86/build/build.ninja" <<EOF
rule pwdoc
  command = env BUILD_DIR=$S86/build/doc 'LIBPIPEWIRE_MODULES=<ul><li>\\ref page_module_access "libpipewire-module-access(7)"</li></ul>' 'PIPEWIRE_PULSE_MODULES=<ul><li>\\ref page_pulse_module_alsa_sink "x(7)"</li></ul>' $S86/build/doc/input-filter-md.py --index ../doc/tree.dox
build doc/index.md: pwdoc
EOF
if drive "$NN" "$TASK" "$S86/build" doc/index.md > "$D/pwdoc.json"; then
  PW_RC=0
else
  PW_RC=1
fi
PW_EMITS=0
[ "$PW_RC" -eq 0 ] && [ -s "$D/pwdoc.json" ] && PW_EMITS=1
# Read BEFORE the control drive overwrites drive.err: a subject that fails
# here must show its own error, not the control's.
PW_ERR=$(tail -3 "$S86/build/drive.err" 2>/dev/null || true)
if drive "$SR6_DRV" "$SR6_TASK" "$S86/build" doc/index.md > "$D/pwdoc.ctl.json"; then
  PWC_RC=0
  PWC_FINDS=$(command grep -c 'Failed to find LIBPIPEWIRE_MODULES' "$S86/build/drive.err" || true)
else
  PWC_RC=1
  PWC_FINDS=$(command grep -c 'Failed to find LIBPIPEWIRE_MODULES' "$S86/build/drive.err" || true)
fi
echo "pwdoc emits=$PW_EMITS; control($SR6_REV) rc=$PWC_RC failed-to-find=$PWC_FINDS"
if [ "${PW_EMITS:-0}" -lt 1 ]; then
  echo "FAIL: a command whose quoted assignment holds spaces did not emit - the second word of the quoted value was resolved as the program"
  [ -n "$PW_ERR" ] && printf '%s\n' "$PW_ERR"
  exit 1
fi
if [ "${PWC_RC:-1}" -eq 0 ]; then
  echo "FAIL: the control ($SR6_REV) emits the quoted-assignment edge, so the fixture does not model the class"
  exit 1
fi
if [ "${PWC_FINDS:-0}" -lt 1 ]; then
  echo "NO ANSWER: the control failed for another reason (no Failed to find line), so its rc is not the class's reading"; tail -3 "$S86/build/drive.err"
  exit 2
fi

# ARM 34: the declared object is the floor; the orig-cc package rides HERE and
# not at a343cbf^.
if [ "${GA_DECL:-0}" -lt 1 ]; then
  echo "NO ANSWER: the gcc-ar fixture does not carry its DECLARED object, so it is broken"; exit 2
fi
if [ "${GA_SRC:-0}" -lt 1 ]; then
  echo "FAIL: an archive command naming gcc-ar did not carry the package that ships it"
  exit 1
fi
if [ "${GA_PATH:-0}" -lt 1 ]; then
  echo "FAIL: an archive command naming gcc-ar carried the package but not its bin on the emitted PATH"
  exit 1
fi
echo "gcc-ar control (a343cbf^) orig-cc in srcs=${GA_PIN_SRC:-unread} bin on PATH=${GA_PIN_PATH:-unread}"
if [ "${GA_PIN_SRC:-0}" -ge 1 ] || [ "${GA_PIN_PATH:-0}" -ge 1 ]; then
  echo "FAIL: a343cbf^ already carries gcc-ar's package, so the fixture does not model the class"
  exit 1
fi
# ---- ARM 87: the version header reaches a compile of the stamp's target ----
# MEASURED on shaderc 2026.1 (B at 743b26b, consumer drv `dmfnccw2`): with
# arm 85's fix the build-version task declared `build-version.inc`, but
# glslc's `main.cc.o`, which depends on the phony stamp alone, carried the
# stamp and not the header, and died as before. Fixed in cba99e9
# (`riding_files`): the header rides the stamp's co-outputs. The consumer
# here is a touch, so no include scan can reach the header another way.
# Subject: the consumer's NIX_NINJA_INPUTS name `build-version.inc`. Floor:
# they name the stamp. Control: 743b26b, the parent of cba99e9, where the
# writer declares the header (arm 85) and no consumer receives it.
RF_REV=$(git -C "$REPO" rev-parse "${NN_RF_REV:-743b26b}") || exit 2
RF_DRV=${NN_RF_DRV:-$(b "git+file://$REPO?rev=$RF_REV#nix-ninja")}
RF_TASK=${NN_RF_TASK:-$(b "git+file://$REPO?rev=$RF_REV#nix-ninja-task")}
S87=$D/buildver-ride; mkdir -p "$S87/build/CMakeFiles" "$S87/src/utils"
: > "$S87/src/utils/update_build_version.py"
cat > "$S87/build/build.ninja" <<EOF
rule buildver
  command = cd $S87/build && $PYREAL/bin/python3 $S87/src/utils/update_build_version.py dummy dummy dummy $S87/build/build-version.inc
rule consume
  command = $CU/bin/touch \$out
build CMakeFiles/build-version: buildver
build glslc.stamp: consume | CMakeFiles/build-version
EOF
rf_read() { # <driver> <task> <tag>: floor header
  drive "$1" "$2" "$S87/build" glslc.stamp > "$D/bvride.$3.json" \
    || { echo "NO ANSWER: the stamp consumer drive ($3) did not emit a derivation"; tail -3 "$S87/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/bvride.$3.json" CMakeFiles/build-version) $(input_entry "$D/bvride.$3.json" build-version.inc)"
}
RF_HERE=$(rf_read "$NN" "$TASK" here) || { echo "$RF_HERE"; exit 2; }
RF_CTL=$(rf_read "$RF_DRV" "$RF_TASK" ctl) || { echo "$RF_CTL"; exit 2; }
read -r RF_FLOOR RF_HDR <<EOT
$RF_HERE
EOT
read -r RFC_FLOOR RFC_HDR <<EOT
$RF_CTL
EOT
echo "riding_files floor=$RF_FLOOR header=$RF_HDR; control($RF_REV) floor=$RFC_FLOOR header=$RFC_HDR"
if [ "${RF_FLOOR:-0}" -lt 1 ] || [ "${RFC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the stamp consumer does not carry the stamp, so its counts are not readings"; exit 2
fi
if [ "${RFC_HDR:-0}" -ge 1 ]; then
  echo "NO ANSWER: $RF_REV already hands the header to the consumer, so the fixture does not model the class"; exit 2
fi
if [ "${RF_HDR:-0}" -lt 1 ]; then
  echo "FAIL: the header update_build_version.py writes does not reach a consumer of its stamp - glslc's main.cc dies build-version.inc: No such file or directory"; exit 1
fi

# ---- ARM 88: a doxygen run behind env, and its man tree riding doc/html ----
# MEASURED on pipewire 1.6.12 (B at 743b26b, task `h7fzizrg`): the docs edge
# runs `env NAME=value 'LIST=<ul>...' <doxygen> doc/Doxyfile`, declares the
# `doc/html` directory, and the Doxyfile quotes its absolute OUTPUT_DIRECTORY
# and gives `MAN_EXTENSION = 3`. The reader wanted doxygen as the first word,
# so `doc/man/man3` was never declared, and each man-fixup edge, depending on
# `doc/html` alone, died reading `doc/html/../man/man3/<page>.3`. Fixed in
# 3bcb10c (`doxygen_run` steps over env and assignments; `doxygen_man_output`
# joins `riding_trees`). Subject one: the docs edge declares `doc/man/man3`.
# Subject two: a consumer of `doc/html` alone carries it. Floor: the docs
# edge declares `doc/html`. Control: 3bcb10c's parent, where neither holds.
DE_REV=$(git -C "$REPO" rev-parse "${NN_DE_REV:-3bcb10c^}") || exit 2
DE_DRV=${NN_DE_DRV:-$(b "git+file://$REPO?rev=$DE_REV#nix-ninja")}
DE_TASK=${NN_DE_TASK:-$(b "git+file://$REPO?rev=$DE_REV#nix-ninja-task")}
DOXY88=$(px 'writeShellScriptBin "doxygen" "exit 0"')
S88=$D/doxyenv; mkdir -p "$S88/source/build/doc"
printf 'OUTPUT_DIRECTORY       = "%s"\nGENERATE_MAN           = YES\nMAN_EXTENSION          = 3\n' "$S88/source/build/doc" > "$S88/source/build/doc/Doxyfile"
cat > "$S88/source/build/build.ninja" <<EOF
rule doxy
  command = env PACKAGE_NAME=pipewire BUILD_DIR=$S88/source/build/doc 'PIPEWIRE_PULSE_MODULES=<ul><li>\\ref page_x "x(7)"</li></ul>' $DOXY88/bin/doxygen doc/Doxyfile
rule fixup
  command = $CU/bin/touch \$out
build doc/html: doxy doc/Doxyfile
build doc/x.7: fixup | doc/html
EOF
de_read() { # <driver> <task> <tag>: floor declared consumer
  drive "$1" "$2" "$S88/source/build" doc/html > "$D/doxyenv.$3.json" \
    || { echo "NO ANSWER: the doxygen-behind-env drive ($3) did not emit a derivation"; tail -3 "$S88/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S88/source/build" doc/x.7 > "$D/doxyenv-man.$3.json" \
    || { echo "NO ANSWER: the man-page consumer drive ($3) did not emit a derivation"; tail -3 "$S88/source/build/drive.err"; exit 2; }
  echo "$(dm_outs "$D/doxyenv.$3.json" doc/html) $(dm_outs "$D/doxyenv.$3.json" doc/man/man3) $(input_entry "$D/doxyenv-man.$3.json" doc/man/man3)"
}
DE_HERE=$(de_read "$NN" "$TASK" here) || { echo "$DE_HERE"; exit 2; }
DE_CTL=$(de_read "$DE_DRV" "$DE_TASK" ctl) || { echo "$DE_CTL"; exit 2; }
read -r DE_FLOOR DE_DECL DE_CONS <<EOT
$DE_HERE
EOT
read -r DEC_FLOOR DEC_DECL DEC_CONS <<EOT
$DE_CTL
EOT
echo "doxygen behind env floor=$DE_FLOOR man3=$DE_DECL consumer-man3=$DE_CONS; control($DE_REV) floor=$DEC_FLOOR man3=$DEC_DECL consumer-man3=$DEC_CONS"
if [ "${DE_FLOOR:-0}" -lt 1 ] || [ "${DEC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the doxygen drive does not declare doc/html, so its counts are not readings"; exit 2
fi
if [ "${DEC_DECL:-0}" -ge 1 ] || [ "${DEC_CONS:-0}" -ge 1 ]; then
  echo "NO ANSWER: $DE_REV already declares or hands on the man tree, so the fixture does not model the class"; exit 2
fi
if [ "${DE_DECL:-0}" -lt 1 ]; then
  echo "FAIL: a doxygen run behind env does not declare its man tree"; exit 1
fi
if [ "${DE_CONS:-0}" -lt 1 ]; then
  echo "FAIL: the man tree does not reach an edge depending on doc/html - pipewire's man-fixup edges die reading doc/html/../man/man3"; exit 1
fi

# ---- ARM 89: the default of an environment lookup a python script runs ----
# MEASURED on nss 3.125.1 (B at 743b26b, task `1201ds78`): `certdata.py`
# runs `subprocess.check_call([os.environ.get('PERL', 'perl'), script] +
# args, env=os.environ)`; the reader took only a string literal as the
# program, so perl was not carried and the task died `FileNotFoundError:
# 'perl'`. Fixed in 7b8a927. The call is verbatim from the task's
# traceback. perl resolves on the drive's PATH through DRIVE_EXTRA_PATH, as
# capnp does in arm 80. Subject: perl's bin is a whole PATH element and perl
# is in `inputs.srcs`. Fixture control: the same lookup with no default names
# nothing. Floor: the declared script operand. Control: 7b8a927's parent.
PE_REV=$(git -C "$REPO" rev-parse "${NN_PE_REV:-7b8a927^}") || exit 2
PE_DRV=${NN_PE_DRV:-$(b "git+file://$REPO?rev=$PE_REV#nix-ninja")}
PE_TASK=${NN_PE_TASK:-$(b "git+file://$REPO?rev=$PE_REV#nix-ninja-task")}
PERL89=$(px perl)
S89=$D/certdata; mkdir -p "$S89/build" "$S89/src"
: > "$S89/src/certdata.txt"
cat > "$S89/src/certdata.py" <<'PYEOF'
import os, subprocess, sys
def main():
    subprocess.check_call([os.environ.get('PERL', 'perl'), script] + args,
                          env=os.environ)
PYEOF
cat > "$S89/src/certdata_nodefault.py" <<'PYEOF'
import os, subprocess, sys
def main():
    subprocess.check_call([os.environ.get('PERL'), script] + args,
                          env=os.environ)
PYEOF
cat > "$S89/build/build.ninja" <<EOF
rule cert
  command = $PYREAL/bin/python3 $S89/src/certdata.py ../src/certdata.txt \$out
rule certnd
  command = $PYREAL/bin/python3 $S89/src/certdata_nodefault.py ../src/certdata.txt \$out
build certdata.c: cert ../src/certdata.txt
build certdata_nd.c: certnd ../src/certdata.txt
EOF
pe_read() { # <driver> <task> <tag>: floor path srcs nd-path nd-srcs
  DRIVE_EXTRA_PATH="$PERL89/bin" drive "$1" "$2" "$S89/build" certdata.c > "$D/certdata.$3.json" \
    || { echo "NO ANSWER: the certdata drive ($3) did not emit a derivation"; tail -3 "$S89/build/drive.err"; exit 2; }
  DRIVE_EXTRA_PATH="$PERL89/bin" drive "$1" "$2" "$S89/build" certdata_nd.c > "$D/certdata-nd.$3.json" \
    || { echo "NO ANSWER: the no-default drive ($3) did not emit a derivation"; tail -3 "$S89/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/certdata.$3.json" ../src/certdata.txt) $(path_has "$D/certdata.$3.json" "$PERL89/bin") $(srcs_has "$D/certdata.$3.json" "$PERL89") $(path_has "$D/certdata-nd.$3.json" "$PERL89/bin") $(srcs_has "$D/certdata-nd.$3.json" "$PERL89")"
}
PE_HERE=$(pe_read "$NN" "$TASK" here) || { echo "$PE_HERE"; exit 2; }
PE_CTL=$(pe_read "$PE_DRV" "$PE_TASK" ctl) || { echo "$PE_CTL"; exit 2; }
read -r PE_FLOOR PE_PATH PE_SRCS PE_NDPATH PE_NDSRCS <<EOT
$PE_HERE
EOT
read -r PEC_FLOOR PEC_PATH PEC_SRCS _ _ <<EOT
$PE_CTL
EOT
echo "certdata floor=$PE_FLOOR perl-path=$PE_PATH perl-srcs=$PE_SRCS no-default path=$PE_NDPATH srcs=$PE_NDSRCS; control($PE_REV) floor=$PEC_FLOOR path=$PEC_PATH srcs=$PEC_SRCS"
if [ "${PE_FLOOR:-0}" -lt 1 ] || [ "${PEC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the certdata drive does not carry its declared input, so its counts are not readings"; exit 2
fi
if [ "${PEC_PATH:-0}" -ge 1 ] || [ "${PEC_SRCS:-0}" -ge 1 ]; then
  echo "NO ANSWER: $PE_REV already carries perl, so the fixture does not model the class"; exit 2
fi
if [ "${PE_PATH:-0}" -lt 1 ] || [ "${PE_SRCS:-0}" -lt 1 ]; then
  echo "FAIL: the default program of an os.environ.get lookup does not reach the task (PATH $PE_PATH, srcs $PE_SRCS) - certdata.py dies FileNotFoundError: perl"; exit 1
fi
if [ "${PE_NDPATH:-0}" -ge 1 ] || [ "${PE_NDSRCS:-0}" -ge 1 ]; then
  echo "FAIL: a lookup with no default carried perl - its emission moved"; exit 1
fi
# The same script in the shape nss actually runs it (B at 0db34d8, task
# `p215lpa8`, still `FileNotFoundError: 'perl'`): gyp's `cd <dir>; python3
# certdata.py ...`, relative to the build dir. The reader took a leading cd
# only before `&&`, so the absolute-path drive above passed while the package
# failed. Fixed in 0a64baa. Subject: perl on PATH and in srcs. Control:
# 0a64baa's parent, where the script is not found and perl is not carried.
GY_REV=$(git -C "$REPO" rev-parse "${NN_GY_REV:-0a64baa^}") || exit 2
GY_DRV=${NN_GY_DRV:-$(b "git+file://$REPO?rev=$GY_REV#nix-ninja")}
GY_TASK=${NN_GY_TASK:-$(b "git+file://$REPO?rev=$GY_REV#nix-ninja-task")}
cat >> "$S89/build/build.ninja" <<EOF
rule certgyp
  command = cd ../src; python3 certdata.py certdata.txt ../build/certdata_gyp.c
build certdata_gyp.c: certgyp ../src/certdata.txt ../src/certdata.py
EOF
gy_read() { # <driver> <task> <tag>: floor path srcs
  DRIVE_EXTRA_PATH="$PERL89/bin:$PYREAL/bin" drive "$1" "$2" "$S89/build" certdata_gyp.c > "$D/certdata-gyp.$3.json" \
    || { echo "NO ANSWER: the gyp-shaped certdata drive ($3) did not emit a derivation"; tail -3 "$S89/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/certdata-gyp.$3.json" ../src/certdata.py) $(path_has "$D/certdata-gyp.$3.json" "$PERL89/bin") $(srcs_has "$D/certdata-gyp.$3.json" "$PERL89")"
}
GY_HERE=$(gy_read "$NN" "$TASK" here) || { echo "$GY_HERE"; exit 2; }
GY_CTL=$(gy_read "$GY_DRV" "$GY_TASK" ctl) || { echo "$GY_CTL"; exit 2; }
read -r GY_FLOOR GY_PATH GY_SRCS <<EOT
$GY_HERE
EOT
read -r GYC_FLOOR GYC_PATH GYC_SRCS <<EOT
$GY_CTL
EOT
echo "certdata behind gyp cd floor=$GY_FLOOR perl-path=$GY_PATH perl-srcs=$GY_SRCS; control($GY_REV) floor=$GYC_FLOOR path=$GYC_PATH srcs=$GYC_SRCS"
if [ "${GY_FLOOR:-0}" -lt 1 ] || [ "${GYC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the gyp-shaped drive does not carry its script, so its counts are not readings"; exit 2
fi
if [ "${GYC_PATH:-0}" -ge 1 ] || [ "${GYC_SRCS:-0}" -ge 1 ]; then
  echo "NO ANSWER: $GY_REV already carries perl behind gyp's cd, so the fixture does not model the class"; exit 2
fi
if [ "${GY_PATH:-0}" -lt 1 ] || [ "${GY_SRCS:-0}" -lt 1 ]; then
  echo "FAIL: a script behind gyp's cd is not read where it runs (PATH $GY_PATH, srcs $GY_SRCS) - nss's certdata task dies FileNotFoundError: perl"; exit 1
fi

# ---- ARM 91: the file a custom target's cmake script configures ----------
# MEASURED on shaderc 2026.1 (B at 0db34d8): `shaderc-pkg-config` declares
# only the extensionless stamp `CMakeFiles/shaderc-pkg-config`, its
# `write_pkg_config.cmake` ends `configure_file(${TEMPLATE_FILE} ${OUT_FILE}
# @ONLY)`, and the install step died `cannot find ".../build/shaderc.pc"`.
# The writes reader ran for dotted stamps and read file(WRITE) only. Fixed
# in 95d7f69. Subject one: the stamp edge declares `shaderc.pc`. Subject
# two: a consumer of the stamp alone carries it. Fixture control: the same
# script under an edge declaring a real output declares nothing more.
# Floor: the stamp edge declares its stamp. Control: 95d7f69's parent.
PC_REV=$(git -C "$REPO" rev-parse "${NN_PC_REV:-95d7f69^}") || exit 2
PC_DRV=${NN_PC_DRV:-$(b "git+file://$REPO?rev=$PC_REV#nix-ninja")}
PC_TASK=${NN_PC_TASK:-$(b "git+file://$REPO?rev=$PC_REV#nix-ninja-task")}
S91=$D/pkgconfig; mkdir -p "$S91/source/build/CMakeFiles" "$S91/source/cmake"
: > "$S91/source/CHANGES"; : > "$S91/source/cmake/shaderc.pc.in"
printf 'file(STRINGS ${CHANGES_FILE} CHANGES_CONTENT)\nconfigure_file(${TEMPLATE_FILE} ${OUT_FILE} @ONLY)\n' > "$S91/source/cmake/write_pkg_config.cmake"
PC_CMD="cd $S91/source/build && $CMAKE_BIN -DCHANGES_FILE=$S91/source/CHANGES -DTEMPLATE_FILE=$S91/source/cmake/shaderc.pc.in -DOUT_FILE=$S91/source/build/shaderc.pc -DLIBS=-lshaderc_shared -P $S91/source/cmake/write_pkg_config.cmake"
cat > "$S91/source/build/build.ninja" <<EOF
rule pc
  command = $PC_CMD
rule consume
  command = $CU/bin/touch \$out
build CMakeFiles/shaderc-pkg-config: pc $S91/source/CHANGES $S91/source/cmake/shaderc.pc.in $S91/source/cmake/write_pkg_config.cmake
build pc.stamp: consume | CMakeFiles/shaderc-pkg-config
build real.out: pc $S91/source/CHANGES $S91/source/cmake/shaderc.pc.in $S91/source/cmake/write_pkg_config.cmake
EOF
pc_read() { # <driver> <task> <tag>: floor declared consumer real-declared
  drive "$1" "$2" "$S91/source/build" CMakeFiles/shaderc-pkg-config > "$D/pc.$3.json" \
    || { echo "NO ANSWER: the pkg-config stamp drive ($3) did not emit a derivation"; tail -3 "$S91/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S91/source/build" pc.stamp > "$D/pc-consumer.$3.json" \
    || { echo "NO ANSWER: the stamp consumer drive ($3) did not emit a derivation"; tail -3 "$S91/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S91/source/build" real.out > "$D/pc-real.$3.json" \
    || { echo "NO ANSWER: the real-output drive ($3) did not emit a derivation"; tail -3 "$S91/source/build/drive.err"; exit 2; }
  echo "$(dm_outs "$D/pc.$3.json" CMakeFiles/shaderc-pkg-config) $(dm_outs "$D/pc.$3.json" shaderc.pc) $(input_entry "$D/pc-consumer.$3.json" shaderc.pc) $(dm_outs "$D/pc-real.$3.json" shaderc.pc)"
}
PC_HERE=$(pc_read "$NN" "$TASK" here) || { echo "$PC_HERE"; exit 2; }
PC_CTL=$(pc_read "$PC_DRV" "$PC_TASK" ctl) || { echo "$PC_CTL"; exit 2; }
read -r PC_FLOOR PC_DECL PC_CONS PC_REAL <<EOT
$PC_HERE
EOT
read -r PCC_FLOOR PCC_DECL PCC_CONS _ <<EOT
$PC_CTL
EOT
echo "configure_file stamp floor=$PC_FLOOR pc=$PC_DECL consumer-pc=$PC_CONS real-output-pc=$PC_REAL; control($PC_REV) floor=$PCC_FLOOR pc=$PCC_DECL consumer-pc=$PCC_CONS"
if [ "${PC_FLOOR:-0}" -lt 1 ] || [ "${PCC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the stamp edge does not declare its stamp, so its counts are not readings"; exit 2
fi
if [ "${PCC_DECL:-0}" -ge 1 ] || [ "${PCC_CONS:-0}" -ge 1 ]; then
  echo "NO ANSWER: $PC_REV already declares or hands on shaderc.pc, so the fixture does not model the class"; exit 2
fi
if [ "${PC_DECL:-0}" -lt 1 ]; then
  echo "FAIL: a custom target's cmake script configures shaderc.pc and the edge does not declare it - shaderc's install dies cannot find build/shaderc.pc"; exit 1
fi
if [ "${PC_CONS:-0}" -lt 1 ]; then
  echo "FAIL: the configured file does not reach a consumer of the custom target's stamp"; exit 1
fi
if [ "${PC_REAL:-0}" -ge 1 ]; then
  echo "FAIL: an edge declaring a real output declared the configured file - its emission moved"; exit 1
fi

# ---- ARM 92: a build-tree file a shell script tests by ./ path -------------
# MEASURED on NetworkManager 1.58.1 (B at 0db34d8, task `4qb8av2j`): the
# `src/core/NetworkManager.ver` edge runs create-exports-NetworkManager.sh,
# which exits "must be called from NetworkManager top build dir after
# building the tree" unless ./src/core/libNetworkManager.a exists; the edge
# declares NetworkManager-all-sym, which links the archive, and never the
# archive. Fixed in 96f7279 (`shell_script_dot_paths`, wired through the
# produced-node route generated qrc members take). Subject: the exports
# task carries the archive. Floor: it carries all-sym. Fixture control: an
# edge that only cats the script carries no archive. Control: 96f7279's
# parent.
NM_REV=$(git -C "$REPO" rev-parse "${NN_NM92_REV:-96f7279^}") || exit 2
NM_DRV=${NN_NM92_DRV:-$(b "git+file://$REPO?rev=$NM_REV#nix-ninja")}
NM_TASK=${NN_NM92_TASK:-$(b "git+file://$REPO?rev=$NM_REV#nix-ninja-task")}
S92=$D/nmexports; mkdir -p "$S92/tools" "$S92/build/src/core"
printf '#!%s/bin/bash\nbase=./src/core/all-sym\ntest -f ./src/core/libNM.a || { echo "must be called from top build dir after building the tree"; exit 1; }\ndo_generate > ./src/core/NM.ver\n' "$BASH" > "$S92/tools/create-exports.sh"
chmod +x "$S92/tools/create-exports.sh"
cat > "$S92/build/build.ninja" <<EOF
rule mk
  command = $CU/bin/touch \$out
rule exports
  command = $S92/tools/create-exports.sh --called-from-build $S92
rule catit
  command = $CU/bin/cat $S92/tools/create-exports.sh > \$out
build src/core/libNM.a: mk
build src/core/all-sym: mk src/core/libNM.a
build src/core/NM.ver: exports | $S92/tools/create-exports.sh src/core/all-sym
build src/core/cat.out: catit | $S92/tools/create-exports.sh src/core/all-sym
EOF
nm_read() { # <driver> <task> <tag>: floor archive cat-archive
  drive "$1" "$2" "$S92/build" src/core/NM.ver > "$D/nmver.$3.json" \
    || { echo "NO ANSWER: the exports drive ($3) did not emit a derivation"; tail -3 "$S92/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S92/build" src/core/cat.out > "$D/nmcat.$3.json" \
    || { echo "NO ANSWER: the cat drive ($3) did not emit a derivation"; tail -3 "$S92/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/nmver.$3.json" src/core/all-sym) $(input_entry "$D/nmver.$3.json" src/core/libNM.a) $(input_entry "$D/nmcat.$3.json" src/core/libNM.a)"
}
NM_HERE=$(nm_read "$NN" "$TASK" here) || { echo "$NM_HERE"; exit 2; }
NM_CTL=$(nm_read "$NM_DRV" "$NM_TASK" ctl) || { echo "$NM_CTL"; exit 2; }
read -r NM_FLOOR NM_AR NM_CAT <<EOT
$NM_HERE
EOT
read -r NMC_FLOOR NMC_AR _ <<EOT
$NM_CTL
EOT
echo "shell script ./ paths floor=$NM_FLOOR archive=$NM_AR cat-archive=$NM_CAT; control($NM_REV) floor=$NMC_FLOOR archive=$NMC_AR"
if [ "${NM_FLOOR:-0}" -lt 1 ] || [ "${NMC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the exports drive does not carry all-sym, so its counts are not readings"; exit 2
fi
if [ "${NMC_AR:-0}" -ge 1 ]; then
  echo "NO ANSWER: $NM_REV already carries the archive, so the fixture does not model the class"; exit 2
fi
if [ "${NM_AR:-0}" -lt 1 ]; then
  echo "FAIL: a build-tree file a shell script tests by ./ path is not carried - NetworkManager.ver's script exits must be called from NetworkManager top build dir"; exit 1
fi
if [ "${NM_CAT:-0}" -ge 1 ]; then
  echo "FAIL: an edge that only reads the script as an argument carried the archive - its emission moved"; exit 1
fi

# ---- ARM 90: the in-tree interpreter a build-tree script's #! names --------
# MEASURED on qemu 11.1.2 (B at 0db34d8, task `3cqwafxc`): capture edges run
# `<build>/pyvenv/bin/meson`, whose `#!` is `<build>/pyvenv/bin/python3`, a
# link configure made; `/bin/sh` reported the script `not found`. 413aed3
# read absolute programs only, while readers receive the command as
# `rewrite_cmdline` respells it, build-dir relative in A and at the /build
# mirror alike, so an A drive models the class. Fixed in 086e074. Subject:
# the capture task carries `pyvenv/bin/python3`. Floor: it carries the
# script. Fixture control: a script whose `#!` names a store interpreter
# carries no venv interpreter. Control: 086e074's parent.
SB_REV=$(git -C "$REPO" rev-parse "${NN_SB_REV:-086e074^}") || exit 2
SB_DRV=${NN_SB_DRV:-$(b "git+file://$REPO?rev=$SB_REV#nix-ninja")}
SB_TASK=${NN_SB_TASK:-$(b "git+file://$REPO?rev=$SB_REV#nix-ninja-task")}
S90=$D/venv; mkdir -p "$S90/build/pyvenv/bin"
ln -sfn "$PYREAL/bin/python3" "$S90/build/pyvenv/bin/python3"
printf '#!%s\nimport sys\n' "$S90/build/pyvenv/bin/python3" > "$S90/build/pyvenv/bin/meson"
printf '#!%s\nimport sys\n' "$PYREAL/bin/python3" > "$S90/build/pyvenv/bin/storepy"
chmod +x "$S90/build/pyvenv/bin/meson" "$S90/build/pyvenv/bin/storepy"
: > "$S90/hmp-commands.hx"
cat > "$S90/build/build.ninja" <<EOF
rule capture
  command = $S90/build/pyvenv/bin/meson --internal exe --capture \$out -- $CU/bin/cat ../hmp-commands.hx
rule storecap
  command = $S90/build/pyvenv/bin/storepy --internal exe --capture \$out -- $CU/bin/cat ../hmp-commands.hx
build hmp-commands.h: capture ../hmp-commands.hx | pyvenv/bin/meson
build hmp-store.h: storecap ../hmp-commands.hx | pyvenv/bin/storepy
EOF
sb_read() { # <driver> <task> <tag>: floor interp store-interp
  drive "$1" "$2" "$S90/build" hmp-commands.h > "$D/venv.$3.json" \
    || { echo "NO ANSWER: the venv capture drive ($3) did not emit a derivation"; tail -3 "$S90/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S90/build" hmp-store.h > "$D/venv-store.$3.json" \
    || { echo "NO ANSWER: the store-interpreter drive ($3) did not emit a derivation"; tail -3 "$S90/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/venv.$3.json" pyvenv/bin/meson) $(input_entry "$D/venv.$3.json" pyvenv/bin/python3) $(input_entry "$D/venv-store.$3.json" pyvenv/bin/python3)"
}
SB_HERE=$(sb_read "$NN" "$TASK" here) || { echo "$SB_HERE"; exit 2; }
SB_CTL=$(sb_read "$SB_DRV" "$SB_TASK" ctl) || { echo "$SB_CTL"; exit 2; }
read -r SB_FLOOR SB_PY SB_STORE <<EOT
$SB_HERE
EOT
read -r SBC_FLOOR SBC_PY _ <<EOT
$SB_CTL
EOT
echo "build-tree interpreter floor=$SB_FLOOR venv-python=$SB_PY store-script-python=$SB_STORE; control($SB_REV) floor=$SBC_FLOOR venv-python=$SBC_PY"
if [ "${SB_FLOOR:-0}" -lt 1 ] || [ "${SBC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the capture drive does not carry its script, so its counts are not readings"; exit 2
fi
if [ "${SBC_PY:-0}" -ge 1 ]; then
  echo "NO ANSWER: $SB_REV already carries the venv interpreter, so the fixture does not model the class"; exit 2
fi
if [ "${SB_PY:-0}" -lt 1 ]; then
  echo "FAIL: the in-tree interpreter a build-tree script names is not carried - qemu's capture edges die pyvenv/bin/meson: not found"; exit 1
fi
if [ "${SB_STORE:-0}" -ge 1 ]; then
  echo "FAIL: a script whose interpreter is a store path carried the venv interpreter - its emission moved"; exit 1
fi

# ---- ARM 93: a sys.path root a script composes from sys.argv[0] ------------
# MEASURED on mesa 26.3.2 (B at 0db34d8, task `mhndddjm`): gfx10_format_table.py
# runs `sys.path.extend([...os.path.dirname(sys.argv[0]), "../../util/format"...])`
# and imports u_format_parse from it; the closure knew __file__ and
# append/insert only. Fixed in 01da8e7. Subject: the task carries
# `../util/format/u_format_parse.py`. Floor: it carries the script. Fixture
# control: a module beside the root that nothing imports is not the subject.
# Control: 01da8e7's parent.
SA_REV=$(git -C "$REPO" rev-parse "${NN_SA_REV:-01da8e7^}") || exit 2
SA_DRV=${NN_SA_DRV:-$(b "git+file://$REPO?rev=$SA_REV#nix-ninja")}
SA_TASK=${NN_SA_TASK:-$(b "git+file://$REPO?rev=$SA_REV#nix-ninja-task")}
S93=$D/argv0; mkdir -p "$S93/src/amd/common" "$S93/src/util/format" "$S93/build"
cat > "$S93/src/amd/common/gfx10_format_table.py" <<'PYEOF'
import os
import sys
UTIL_FORMAT = os.path.abspath(os.path.join(os.path.dirname(sys.argv[0]), "../../util/format"))
sys.path.extend([UTIL_FORMAT])
from u_format_parse import *
PYEOF
printf 'X = 1\n' > "$S93/src/util/format/u_format_parse.py"
: > "$S93/src/util/format/u_format.yaml"
cat > "$S93/build/build.ninja" <<EOF
rule gen
  command = $PYREAL/bin/python3 ../src/amd/common/gfx10_format_table.py ../src/util/format/u_format.yaml > \$out
build gfx10_format_table.c: gen ../src/amd/common/gfx10_format_table.py ../src/util/format/u_format.yaml
EOF
sa_read() { # <driver> <task> <tag>: floor module
  drive "$1" "$2" "$S93/build" gfx10_format_table.c > "$D/argv0.$3.json" \
    || { echo "NO ANSWER: the sys.argv[0] drive ($3) did not emit a derivation"; tail -3 "$S93/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/argv0.$3.json" ../src/amd/common/gfx10_format_table.py) $(input_entry "$D/argv0.$3.json" ../src/util/format/u_format_parse.py)"
}
SA_HERE=$(sa_read "$NN" "$TASK" here) || { echo "$SA_HERE"; exit 2; }
SA_CTL=$(sa_read "$SA_DRV" "$SA_TASK" ctl) || { echo "$SA_CTL"; exit 2; }
read -r SA_FLOOR SA_MOD <<EOT
$SA_HERE
EOT
read -r SAC_FLOOR SAC_MOD <<EOT
$SA_CTL
EOT
echo "sys.argv[0] root floor=$SA_FLOOR module=$SA_MOD; control($SA_REV) floor=$SAC_FLOOR module=$SAC_MOD"
if [ "${SA_FLOOR:-0}" -lt 1 ] || [ "${SAC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the generator drive does not carry its script, so its counts are not readings"; exit 2
fi
if [ "${SAC_MOD:-0}" -ge 1 ]; then
  echo "NO ANSWER: $SA_REV already carries u_format_parse.py, so the fixture does not model the class"; exit 2
fi
if [ "${SA_MOD:-0}" -lt 1 ]; then
  echo "FAIL: a module on a sys.path root composed from sys.argv[0] is not carried - mesa's gfx10_format_table.py dies No module named u_format_parse"; exit 1
fi

# ---- ARM 94: a no-op edge's outputs belong to the edge that writes them ------
# MEASURED on qemu 11.1.2 (B at 01da8e7, task `4msnancw`): qapi-gen.py
# `-o tests` writes tests/include/*-sub-module.{c,h} beside its declared
# outputs, and meson declares those files on a second target whose command
# is `python3 -c ''`, its inputs the first target's outputs. The no-op task
# died "declared output tests/include/test-qapi-commands-sub-module.c was
# not written by the command". Fixture: both edges as qemu's build.ninja
# spells them. `-t drv` prints only the target's own derivation, so the
# arm drives twice: the producer target, whose derivation must declare the
# no-op edge's output beside its own (the floor), and the no-op target,
# which must carry the producer's copy as a seed and copy it in. Control:
# eb85486^.
NO_REV=$(git -C "$REPO" rev-parse "${NN_NO_REV:-eb85486^}") || exit 2
NO_DRV=${NN_NO_DRV:-$(b "git+file://$REPO?rev=$NO_REV#nix-ninja")}
NO_TASK=${NN_NO_TASK:-$(b "git+file://$REPO?rev=$NO_REV#nix-ninja-task")}
S94=$D/noopedge; mkdir -p "$S94/source/scripts" "$S94/source/tests/qapi-schema" "$S94/source/build"
printf '#!/bin/sh\nexit 0\n' > "$S94/source/scripts/qapi-gen.py"
printf '{}\n' > "$S94/source/tests/qapi-schema/qapi-schema-test.json"
printf 'rule CUSTOM_COMMAND\n  command = $COMMAND\nbuild tests/test-qapi-types.c tests/test-qapi-types.h: CUSTOM_COMMAND ../tests/qapi-schema/qapi-schema-test.json\n  COMMAND = %s/bin/python3 %s/source/scripts/qapi-gen.py -o %s/source/build/tests -b -p test- ../tests/qapi-schema/qapi-schema-test.json --suppress-tracing\nbuild tests/include/test-qapi-types-sub-module.c tests/include/test-qapi-types-sub-module.h: CUSTOM_COMMAND tests/test-qapi-types.c tests/test-qapi-types.h\n  COMMAND = %s/bin/python3 -c %s\n' \
  "$PYREAL" "$S94" "$S94" "$PYREAL" "''" > "$S94/source/build/build.ninja"
no_read() { # <driver> <task> <tag>: floor declared seed cp
  drive "$1" "$2" "$S94/source/build" tests/test-qapi-types.c > "$D/noop-prod.$3.json" \
    || { echo "NO ANSWER: the qapi-gen producer drive ($3) did not emit a derivation"; tail -3 "$S94/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S94/source/build" tests/include/test-qapi-types-sub-module.c > "$D/noop.$3.json" \
    || { echo "NO ANSWER: the no-op edge drive ($3) did not emit a derivation"; tail -3 "$S94/source/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/noop-prod.$3.json" 'tests/test-qapi-types.c') $(carries_outputs "$D/noop-prod.$3.json" 'tests/include/test-qapi-types-sub-module.c') $(carries_inputs "$D/noop.$3.json" '.nn-configured/tests/include/test-qapi-types-sub-module.c') $(carries "$D/noop.$3.json" "test -e '[^']*tests/include/test-qapi-types-sub-module[.]c' || cp")"
}
NO_HERE=$(no_read "$NN" "$TASK" here) || { echo "$NO_HERE"; exit 2; }
NO_CTL=$(no_read "$NO_DRV" "$NO_TASK" ctl) || { echo "$NO_CTL"; exit 2; }
read -r NO_FLOOR NO_DECL NO_SEED NO_CP <<EOT
$NO_HERE
EOT
read -r NOC_FLOOR NOC_DECL NOC_SEED NOC_CP <<EOT
$NO_CTL
EOT
echo "no-op edge floor=$NO_FLOOR declared=$NO_DECL seed=$NO_SEED cp=$NO_CP; control($NO_REV) floor=$NOC_FLOOR declared=$NOC_DECL seed=$NOC_SEED cp=$NOC_CP"
if [ "${NO_FLOOR:-0}" -lt 1 ] || [ "${NOC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the producer drive does not emit the producer's own output, so its counts are not readings"; exit 2
fi
if [ "${NOC_DECL:-0}" -ge 1 ] || [ "$((NOC_SEED + NOC_CP))" -ge 1 ]; then
  echo "NO ANSWER: $NO_REV already hands the no-op edge's outputs to their writer, so the fixture does not model the class"; exit 2
fi
if [ "${NO_DECL:-0}" -lt 1 ] || [ "${NO_SEED:-0}" -lt 1 ] || [ "${NO_CP:-0}" -lt 1 ]; then
  echo "FAIL: a no-op edge's output is not declared by the edge that writes it and copied in - the no-op task's written-output check will fail"; exit 1
fi


# ---- ARM 95: the module files a cbindgen crate root names -----------------
# MEASURED on mesa 26.3.2 (B at 93f5a32, task `0mnyf5vn`): the nil.h edge
# runs `cbindgen -q --config ... --output src/nouveau/nil/nil.h --depfile
# ... -- ../src/nouveau/nil/lib.rs` and declares lib.rs and cbindgen.toml
# only. cbindgen skips a module file it cannot open, so the sandbox wrote a
# header with no type and the bindgen edge reading it died on incomplete
# nil_* structs (task `wnhw33n2`). Fixture: that argv with a root naming
# `mod descriptor;` and a `#[path]` module. Negative: a .rs beside them that
# nothing names is not carried. cbindgen is a stand-in (`-t drv` runs
# nothing). Control: ebce8de, the parent of aa5d4a2.
CB_REV=$(git -C "$REPO" rev-parse "${NN_CB_REV:-ebce8de}") || exit 2
CB_DRV=${NN_CB_DRV:-$(b "git+file://$REPO?rev=$CB_REV#nix-ninja")}
CB_TASK=${NN_CB_TASK:-$(b "git+file://$REPO?rev=$CB_REV#nix-ninja-task")}
CBG=$(px 'writeShellScriptBin "cbindgen" "exit 0"')
[ -x "$CBG/bin/cbindgen" ] || { echo "NO ANSWER: the cbindgen stand-in did not build"; exit 2; }
S95=$D/cbindgen; mkdir -p "$S95/source/src/nil/fmt" "$S95/source/build/src/nil"
printf 'mod descriptor;\n#[path = "fmt/table.rs"]\nmod format;\n' > "$S95/source/src/nil/lib.rs"
printf 'pub struct Descriptor;\n' > "$S95/source/src/nil/descriptor.rs"
printf 'pub struct Format;\n' > "$S95/source/src/nil/fmt/table.rs"
printf 'pub fn unused() {}\n' > "$S95/source/src/nil/unrelated.rs"
: > "$S95/source/src/nil/cbindgen.toml"
printf 'rule CUSTOM_COMMAND_DEP\n  command = $COMMAND\n  deps = gcc\n  depfile = $DEPFILE_UNQUOTED\nbuild src/nil/nil.h: CUSTOM_COMMAND_DEP ../src/nil/cbindgen.toml ../src/nil/lib.rs\n  DEPFILE_UNQUOTED = src/nil/nil.h.d\n  COMMAND = %s/bin/cbindgen -q --config ../src/nil/cbindgen.toml --lang c --output src/nil/nil.h --depfile src/nil/nil.h.d -- ../src/nil/lib.rs\n' \
  "$CBG" > "$S95/source/build/build.ninja"
cb_read() { # <driver> <task> <tag>: floor module path unrelated
  drive "$1" "$2" "$S95/source/build" src/nil/nil.h > "$D/cbindgen.$3.json" \
    || { echo "NO ANSWER: the cbindgen drive ($3) did not emit a derivation"; tail -3 "$S95/source/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/cbindgen.$3.json" 'src/nil/lib.rs') $(carries_inputs "$D/cbindgen.$3.json" 'src/nil/descriptor.rs') $(carries_inputs "$D/cbindgen.$3.json" 'src/nil/fmt/table.rs') $(carries_inputs "$D/cbindgen.$3.json" 'unrelated.rs')"
}
CB_HERE=$(cb_read "$NN" "$TASK" here) || { echo "$CB_HERE"; exit 2; }
CB_CTL=$(cb_read "$CB_DRV" "$CB_TASK" ctl) || { echo "$CB_CTL"; exit 2; }
read -r CB_FLOOR CB_MOD CB_PATH CB_UNREL <<EOT
$CB_HERE
EOT
read -r CBC_FLOOR CBC_MOD CBC_PATH CBC_UNREL <<EOT
$CB_CTL
EOT
echo "cbindgen modules floor=$CB_FLOOR module=$CB_MOD path-attr=$CB_PATH unrelated=$CB_UNREL; control($CB_REV) floor=$CBC_FLOOR module=$CBC_MOD path-attr=$CBC_PATH unrelated=$CBC_UNREL"
if [ "${CB_FLOOR:-0}" -lt 1 ] || [ "${CBC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: a cbindgen drive does not carry its own crate root, so its counts are not readings"; exit 2
fi
if [ "$((CBC_MOD + CBC_PATH))" -ge 1 ]; then
  echo "NO ANSWER: $CB_REV already carries the crate's module files, so the fixture does not model the class"; exit 2
fi
if [ "${CB_MOD:-0}" -lt 1 ] || [ "${CB_PATH:-0}" -lt 1 ]; then
  echo "FAIL: a cbindgen run does not carry the module files its crate root names - mesa's nil.h is written empty"; exit 1
fi
if [ "${CB_UNREL:-0}" -ge 1 ]; then
  echo "FAIL: a cbindgen run carries a .rs file its crate never names - its emission moved"; exit 1
fi

# ---- ARM 96: the qapi-features pair qapi-gen writes, declared and handed on -
# MEASURED on qemu 11.1.2 (B at 93f5a32, task `zzjdk90s`): qapi-gen writes
# <dir>/<prefix>qapi-features.{c,h} on every run, the generated sources
# include the header, and `qapi/meson.build` lists neither; every compile
# of a generated qapi source died `qapi-features.h: No such file or
# directory`. Fixture: the `qapi` target as qemu's build.ninja spells it,
# and a touch consuming one declared output, so no include scan can reach
# the header another way. Readings: the generator declares the header
# (floor: its own declared output), and the consumer receives it (floor:
# the declared output it names). Negative: another python generator with
# the same -o declares nothing extra. Control: aa5d4a2, the parent of
# 1389184.
QF_REV=$(git -C "$REPO" rev-parse "${NN_QF_REV:-aa5d4a2}") || exit 2
QF_DRV=${NN_QF_DRV:-$(b "git+file://$REPO?rev=$QF_REV#nix-ninja")}
QF_TASK=${NN_QF_TASK:-$(b "git+file://$REPO?rev=$QF_REV#nix-ninja-task")}
S96=$D/qapifeat; mkdir -p "$S96/source/scripts" "$S96/source/qapi" "$S96/source/build"
printf '#!/bin/sh\nexit 0\n' > "$S96/source/scripts/qapi-gen.py"
printf '#!/bin/sh\nexit 0\n' > "$S96/source/scripts/other-gen.py"
printf '{}\n' > "$S96/source/qapi/qapi-schema.json"
printf 'rule CUSTOM_COMMAND\n  command = $COMMAND\nrule consume\n  command = %s/bin/touch $out\nbuild qapi/qapi-types.c qapi/qapi-types.h: CUSTOM_COMMAND ../qapi/qapi-schema.json\n  COMMAND = %s/bin/python3 %s/source/scripts/qapi-gen.py -o qapi -b ../qapi/qapi-schema.json\nbuild qapi-consumer.stamp: consume | qapi/qapi-types.c\nbuild other/other.c: CUSTOM_COMMAND ../qapi/qapi-schema.json\n  COMMAND = %s/bin/python3 %s/source/scripts/other-gen.py -o other ../qapi/qapi-schema.json\n' \
  "$CU" "$PYREAL" "$S96" "$PYREAL" "$S96" > "$S96/source/build/build.ninja"
qf_read() { # <driver> <task> <tag>: floor declared cfloor received other
  drive "$1" "$2" "$S96/source/build" qapi/qapi-types.c > "$D/qapifeat.$3.json" \
    || { echo "NO ANSWER: the qapi-gen drive ($3) did not emit a derivation"; tail -3 "$S96/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S96/source/build" qapi-consumer.stamp > "$D/qapifeat-use.$3.json" \
    || { echo "NO ANSWER: the qapi consumer drive ($3) did not emit a derivation"; tail -3 "$S96/source/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S96/source/build" other/other.c > "$D/qapifeat-other.$3.json" \
    || { echo "NO ANSWER: the other generator drive ($3) did not emit a derivation"; tail -3 "$S96/source/build/drive.err"; exit 2; }
  echo "$(carries_outputs "$D/qapifeat.$3.json" 'qapi/qapi-types.c') $(carries_outputs "$D/qapifeat.$3.json" 'qapi/qapi-features.h') $(input_entry "$D/qapifeat-use.$3.json" qapi/qapi-types.c) $(input_entry "$D/qapifeat-use.$3.json" qapi/qapi-features.h) $(carries_outputs "$D/qapifeat-other.$3.json" 'qapi-features')"
}
QF_HERE=$(qf_read "$NN" "$TASK" here) || { echo "$QF_HERE"; exit 2; }
QF_CTL=$(qf_read "$QF_DRV" "$QF_TASK" ctl) || { echo "$QF_CTL"; exit 2; }
read -r QF_FLOOR QF_DECL QF_CFLOOR QF_RECV QF_OTHER <<EOT
$QF_HERE
EOT
read -r QFC_FLOOR QFC_DECL QFC_CFLOOR QFC_RECV QFC_OTHER <<EOT
$QF_CTL
EOT
echo "qapi-features floor=$QF_FLOOR declared=$QF_DECL consumer-floor=$QF_CFLOOR received=$QF_RECV other=$QF_OTHER; control($QF_REV) floor=$QFC_FLOOR declared=$QFC_DECL consumer-floor=$QFC_CFLOOR received=$QFC_RECV other=$QFC_OTHER"
if [ "${QF_FLOOR:-0}" -lt 1 ] || [ "${QFC_FLOOR:-0}" -lt 1 ] || [ "${QF_CFLOOR:-0}" -lt 1 ] || [ "${QFC_CFLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the qapi-gen drives do not carry their own declared output, so their counts are not readings"; exit 2
fi
if [ "$((QFC_DECL + QFC_RECV))" -ge 1 ]; then
  echo "NO ANSWER: $QF_REV already declares or hands on the qapi-features pair, so the fixture does not model the class"; exit 2
fi
if [ "${QF_DECL:-0}" -lt 1 ] || [ "${QF_RECV:-0}" -lt 1 ]; then
  echo "FAIL: the qapi-features header qapi-gen writes is not declared and handed to a consumer - qemu's qapi compiles die qapi-features.h: No such file or directory"; exit 1
fi
if [ "${QF_OTHER:-0}" -ge 1 ]; then
  echo "FAIL: a generator that is not qapi-gen declared a qapi-features file - its emission moved"; exit 1
fi


# ---- ARM 97: a no-op edge no producer covers is a phony --------------------
# MEASURED on nss 3.125.1 (B at 93f5a32, task `jd7203zc`): with FIPS off,
# gyp's signing action is `cd ../../; true` over four $out/lib/*.chk whose
# inputs four link edges write; nothing writes a .chk, and the task died
# "declared output .nn-outer/lib/libfreebl3.chk was not written by the
# command". Fixed in 82ada07: the edge is scheduled as a phony, so its
# outputs never exist, as under ninja, and a consumer inherits its inputs.
# Fixture: that shape over two touch-made libraries, consumed by a stamp
# edge as gyp writes one. Subject: the stamp's NIX_NINJA_INPUTS name a
# library and no .chk. Negative: the same edge over a .chk already on disk
# (configure wrote it) keeps its task, so its stamp carries the .chk.
# Control: 3c4a8b3, the parent of 82ada07.
NP_REV=$(git -C "$REPO" rev-parse "${NN_NP_REV:-3c4a8b3}") || exit 2
NP_DRV=${NN_NP_DRV:-$(b "git+file://$REPO?rev=$NP_REV#nix-ninja")}
NP_TASK=${NN_NP_TASK:-$(b "git+file://$REPO?rev=$NP_REV#nix-ninja-task")}
S97=$D/noopphony; mkdir -p "$S97/source/out/Release/chk"
: > "$S97/source/out/Release/foo.c"
: > "$S97/source/out/Release/chk/disk.chk"
cat > "$S97/source/out/Release/build.ninja" <<EOF
rule link
  command = $CU/bin/touch \$out
rule sign
  command = cd ../../; true
  restat = 1
rule stamp
  command = $CU/bin/touch \$out
build lib/libfoo.so: link foo.c
build lib/libbar.so: link foo.c
build chk/libfoo.chk chk/libbar.chk: sign lib/libfoo.so lib/libbar.so
build chk/disk.chk: sign lib/libfoo.so lib/libbar.so
build sign.stamp: stamp chk/libfoo.chk chk/libbar.chk
build signdisk.stamp: stamp chk/disk.chk
EOF
np_read() { # <driver> <task> <tag>: lib chk diskchk
  drive "$1" "$2" "$S97/source/out/Release" sign.stamp > "$D/noopphony.$3.json" \
    || { echo "NO ANSWER: the signing stamp drive ($3) did not emit a derivation"; tail -3 "$S97/source/out/Release/drive.err"; exit 2; }
  drive "$1" "$2" "$S97/source/out/Release" signdisk.stamp > "$D/noopphony-disk.$3.json" \
    || { echo "NO ANSWER: the on-disk signing stamp drive ($3) did not emit a derivation"; tail -3 "$S97/source/out/Release/drive.err"; exit 2; }
  echo "$(input_entry "$D/noopphony.$3.json" lib/libfoo.so) $(input_entry "$D/noopphony.$3.json" chk/libfoo.chk) $(input_entry "$D/noopphony-disk.$3.json" chk/disk.chk)"
}
NP_HERE=$(np_read "$NN" "$TASK" here) || { echo "$NP_HERE"; exit 2; }
NP_CTL=$(np_read "$NP_DRV" "$NP_TASK" ctl) || { echo "$NP_CTL"; exit 2; }
read -r NP_LIB NP_CHK NP_DISK <<EOT
$NP_HERE
EOT
read -r NPC_LIB NPC_CHK NPC_DISK <<EOT
$NP_CTL
EOT
echo "no-op phony lib=$NP_LIB chk=$NP_CHK disk-chk=$NP_DISK; control($NP_REV) lib=$NPC_LIB chk=$NPC_CHK disk-chk=$NPC_DISK"
if [ "${NPC_CHK:-0}" -lt 1 ] || [ "${NPC_DISK:-0}" -lt 1 ]; then
  echo "NO ANSWER: at $NP_REV the stamps do not carry the .chk files, so the fixture does not model the class"; exit 2
fi
if [ "${NP_CHK:-0}" -ge 1 ] || [ "${NP_LIB:-0}" -lt 1 ]; then
  echo "FAIL: a no-op edge no producer covers still runs as a task - nss's signing action dies on the .chk it never writes"; exit 1
fi
if [ "${NP_DISK:-0}" -lt 1 ]; then
  echo "FAIL: a no-op edge over an output already on disk lost its task - a consumer no longer receives the configured file"; exit 1
fi

# ---- ARM 98: a build-tree script's interpreter behind meson's absolute env --
# MEASURED on qemu 11.1.2 (B at ad9c4b4, docs.stamp, drv `kxy784rc`): meson
# writes the docs edge as `<coreutils>/bin/env CONFDIR=/etc/qemu
# <build>/pyvenv/bin/sphinx-build ...`. Only a bare `env` was stepped over, so
# env was read as the program and the script's `#!` interpreter
# `<build>/pyvenv/bin/python3` was not carried: exit 127. Fixed in 8d244d1.
# Subject: the docs task carries `pyvenv/bin/python3`. Floor: it carries the
# script. Fixture control: the same command running a script whose `#!` names
# a store interpreter carries no venv interpreter. Control: df38bff, the
# parent.
AE_REV=$(git -C "$REPO" rev-parse "${NN_AE_REV:-df38bff}") || exit 2
AE_DRV=${NN_AE_DRV:-$(b "git+file://$REPO?rev=$AE_REV#nix-ninja")}
AE_TASK=${NN_AE_TASK:-$(b "git+file://$REPO?rev=$AE_REV#nix-ninja-task")}
S98=$D/absenv; mkdir -p "$S98/build/pyvenv/bin" "$S98/docs"
ln -sfn "$PYREAL/bin/python3" "$S98/build/pyvenv/bin/python3"
printf '#!%s\nimport sys\n' "$S98/build/pyvenv/bin/python3" > "$S98/build/pyvenv/bin/sphinx-build"
printf '#!%s\nimport sys\n' "$PYREAL/bin/python3" > "$S98/build/pyvenv/bin/storepy"
chmod +x "$S98/build/pyvenv/bin/sphinx-build" "$S98/build/pyvenv/bin/storepy"
: > "$S98/docs/index.rst"
cat > "$S98/build/build.ninja" <<EOF
rule docs
  command = $CU/bin/env CONFDIR=/etc/qemu $S98/build/pyvenv/bin/sphinx-build -q -b html $S98/docs \$out
rule storedocs
  command = $CU/bin/env CONFDIR=/etc/qemu $S98/build/pyvenv/bin/storepy -q -b html $S98/docs \$out
build docs.stamp: docs ../docs/index.rst | pyvenv/bin/sphinx-build
build store.stamp: storedocs ../docs/index.rst | pyvenv/bin/storepy
EOF
ae_read() { # <driver> <task> <tag>: floor interp store-interp
  drive "$1" "$2" "$S98/build" docs.stamp > "$D/absenv.$3.json" \
    || { echo "NO ANSWER: the absolute-env docs drive ($3) did not emit a derivation"; tail -3 "$S98/build/drive.err"; exit 2; }
  drive "$1" "$2" "$S98/build" store.stamp > "$D/absenv-store.$3.json" \
    || { echo "NO ANSWER: the absolute-env store-interpreter drive ($3) did not emit a derivation"; tail -3 "$S98/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/absenv.$3.json" pyvenv/bin/sphinx-build) $(input_entry "$D/absenv.$3.json" pyvenv/bin/python3) $(input_entry "$D/absenv-store.$3.json" pyvenv/bin/python3)"
}
AE_HERE=$(ae_read "$NN" "$TASK" here) || { echo "$AE_HERE"; exit 2; }
AE_CTL=$(ae_read "$AE_DRV" "$AE_TASK" ctl) || { echo "$AE_CTL"; exit 2; }
read -r AE_FLOOR AE_PY AE_STORE <<EOT
$AE_HERE
EOT
read -r AEC_FLOOR AEC_PY _ <<EOT
$AE_CTL
EOT
echo "absolute-env interpreter floor=$AE_FLOOR venv-python=$AE_PY store-script-python=$AE_STORE; control($AE_REV) floor=$AEC_FLOOR venv-python=$AEC_PY"
if [ "${AE_FLOOR:-0}" -lt 1 ] || [ "${AEC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the docs drive does not carry its script, so its counts are not readings"; exit 2
fi
if [ "${AEC_PY:-0}" -ge 1 ]; then
  echo "NO ANSWER: $AE_REV already carries the venv interpreter behind an absolute env, so the fixture does not model the class"; exit 2
fi
if [ "${AE_PY:-0}" -lt 1 ]; then
  echo "FAIL: behind an absolute env the in-tree interpreter a build-tree script names is not carried - qemu's docs edge exits 127"; exit 1
fi
if [ "${AE_STORE:-0}" -ge 1 ]; then
  echo "FAIL: a script whose interpreter is a store path carried the venv interpreter behind env - its emission moved"; exit 1
fi

# ---- ARM 99: a macro include followed by a comment -------------------------
# MEASURED on qemu 11.1.2 (B at ad9c4b4, tasks `79dcnxq6` kvm apic and
# tdvf-hob): target/i386/kvm/tdx.h writes `#include CONFIG_DEVICES /*
# CONFIG_TDX */`, the name given by `-DCONFIG_DEVICES=...`. The scan read the
# comment into the token, called the use unresolvable and asked for the
# preprocessor, which failed on a header another edge had not generated yet;
# the scan's answer was kept and lacked the configure-made header. Fixed in
# df38bff. Fixture: that shape, a configure-made conf.h on disk and a
# generated gen.h declared but not written, so the control's fallback fails as
# qemu's did. Subject: the compile carries conf.h. Floor: it carries tdx.h.
# Control: dd64a2b, the parent.
MC_REV=$(git -C "$REPO" rev-parse "${NN_MC_REV:-dd64a2b}") || exit 2
MC_DRV=${NN_MC_DRV:-$(b "git+file://$REPO?rev=$MC_REV#nix-ninja")}
MC_TASK=${NN_MC_TASK:-$(b "git+file://$REPO?rev=$MC_REV#nix-ninja-task")}
S99=$D/macrocomment; mkdir -p "$S99/source/hw" "$S99/source/build"
printf '#include "gen.h"\n#include "tdx.h"\nint x;\n' > "$S99/source/hw/apic.c"
printf '#include CONF_DEVICES /* CONFIG_TDX */\n' > "$S99/source/hw/tdx.h"
printf '#define CONFIG_TDX 1\n' > "$S99/source/build/conf-devices.h"
cat > "$S99/source/build/build.ninja" <<EOF
rule gen
  command = $CU/bin/touch \$out
rule cc
  command = $CC/bin/gcc -I. -I../hw '-DCONF_DEVICES="conf-devices.h"' -c \$in -o \$out
build gen.h: gen
build apic.o: cc ../hw/apic.c || gen.h
EOF
mc_read() { # <driver> <task> <tag>: floor conf
  drive "$1" "$2" "$S99/source/build" apic.o > "$D/macrocomment.$3.json" \
    || { echo "NO ANSWER: the commented macro include drive ($3) did not emit a derivation"; tail -3 "$S99/source/build/drive.err"; exit 2; }
  echo "$(carries_inputs "$D/macrocomment.$3.json" 'hw/tdx.h') $(input_entry "$D/macrocomment.$3.json" conf-devices.h)"
}
MC_HERE=$(mc_read "$NN" "$TASK" here) || { echo "$MC_HERE"; exit 2; }
MC_CTL=$(mc_read "$MC_DRV" "$MC_TASK" ctl) || { echo "$MC_CTL"; exit 2; }
read -r MC_FLOOR MC_CONF <<EOT
$MC_HERE
EOT
read -r MCC_FLOOR MCC_CONF <<EOT
$MC_CTL
EOT
echo "commented macro include floor=$MC_FLOOR conf=$MC_CONF; control($MC_REV) floor=$MCC_FLOOR conf=$MCC_CONF"
if [ "${MC_FLOOR:-0}" -lt 1 ] || [ "${MCC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the compile does not carry tdx.h, so its counts are not readings"; exit 2
fi
if [ "${MCC_CONF:-0}" -ge 1 ]; then
  echo "NO ANSWER: $MC_REV already carries conf-devices.h, so the fixture does not model the class"; exit 2
fi
if [ "${MC_CONF:-0}" -lt 1 ]; then
  echo "FAIL: a macro include followed by a comment is not resolved - qemu's tdx.h includers lack the config-devices header"; exit 1
fi

# ---- ARM 100: a linker file named by -Xlinker inside a ninja rspfile -------
# MEASURED on qemu 11.1.2 (B at 4d48651, tasks `c37y57n6` and `hrm0sr5l`, the
# i386 and x86_64 emulator links): meson writes the link arguments into the
# edge's rspfile, and the plugin symbol list arrives as `-Xlinker
# --dynamic-list=<build>/plugins/qemu-plugin.symbols`, a file configure
# writes. The -Wl reader read only the command line and only `-Wl,` groups:
# `cannot open linker script file`. Fixed in 5594e15. Subject: the link
# carries plugins/syms.list. Floor: it carries its object. Fixture control: a
# map named by `-Xlinker -Map -Xlinker` is an output and is not carried, though
# it is on disk. Control: 4d48651, the parent.
XL_REV=$(git -C "$REPO" rev-parse "${NN_XL_REV:-4d48651}") || exit 2
XL_DRV=${NN_XL_DRV:-$(b "git+file://$REPO?rev=$XL_REV#nix-ninja")}
XL_TASK=${NN_XL_TASK:-$(b "git+file://$REPO?rev=$XL_REV#nix-ninja-task")}
S100=$D/xlinker; mkdir -p "$S100/source/build/plugins"
printf 'int main(void){return 0;}\n' > "$S100/source/main.c"
printf '{ qemu_plugin_api; };\n' > "$S100/source/build/plugins/syms.list"
: > "$S100/source/build/app.map"
cat > "$S100/source/build/build.ninja" <<NINJA
rule cc
  command = $CC/bin/gcc -c \$in -o \$out
rule link
  command = $CC/bin/gcc @\$out.rsp
  rspfile = \$out.rsp
  rspfile_content = \$in \$LINK_ARGS
build main.o: cc ../main.c
build app: link main.o
  LINK_ARGS = -o app -Wl,--as-needed -Xlinker --dynamic-list=$S100/source/build/plugins/syms.list -Xlinker -Map -Xlinker app.map
NINJA
xl_read() { # <driver> <task> <tag>: floor syms map
  drive "$1" "$2" "$S100/source/build" app > "$D/xlinker.$3.json" \
    || { echo "NO ANSWER: the -Xlinker rspfile link drive ($3) did not emit a derivation"; tail -3 "$S100/source/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/xlinker.$3.json" main.o) $(input_entry "$D/xlinker.$3.json" plugins/syms.list) $(input_entry "$D/xlinker.$3.json" app.map)"
}
XL_HERE=$(xl_read "$NN" "$TASK" here) || { echo "$XL_HERE"; exit 2; }
XL_CTL=$(xl_read "$XL_DRV" "$XL_TASK" ctl) || { echo "$XL_CTL"; exit 2; }
read -r XL_FLOOR XL_SYMS XL_MAP <<EOT
$XL_HERE
EOT
read -r XLC_FLOOR XLC_SYMS _ <<EOT
$XL_CTL
EOT
echo "xlinker rspfile floor=$XL_FLOOR syms=$XL_SYMS map=$XL_MAP; control($XL_REV) floor=$XLC_FLOOR syms=$XLC_SYMS"
if [ "${XL_FLOOR:-0}" -lt 1 ] || [ "${XLC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the link does not carry its object, so its counts are not readings"; exit 2
fi
if [ "${XLC_SYMS:-0}" -ge 1 ]; then
  echo "NO ANSWER: $XL_REV already carries the -Xlinker file from the rspfile, so the fixture does not model the class"; exit 2
fi
if [ "${XL_SYMS:-0}" -lt 1 ]; then
  echo "FAIL: a linker file named by -Xlinker in the rspfile is not carried - qemu's emulator links cannot open their symbol list"; exit 1
fi
if [ "${XL_MAP:-0}" -ge 1 ]; then
  echo "FAIL: a map the linker writes, named across two -Xlinker pairs, was carried as an input"; exit 1
fi

# ---- ARM 101: what a sphinx run reads outside its source dir ---------------
# MEASURED on qemu 11.1.2 (B at 4d48651, tasks `6k06b9cm` docs.stamp and
# `qlbzxfr9` doc-good.txt): docs/conf.py opens `../VERSION` and parses it at
# load, and the extensions read files directives name against the source
# root (`.. kernel-doc:: include/qom/object.h`). The edge declares conf.py
# alone: `invalid literal for int() with base 10: 'unknown version'`. Fixed in
# 09d0093. Subject: the docs task carries ../VERSION and ../include/qom/x.h.
# Floor: it carries conf.py. Fixture control: a file named only in a conf.py
# comment is not carried. Control: 5594e15, the parent.
SX_REV=$(git -C "$REPO" rev-parse "${NN_SX_REV:-5594e15}") || exit 2
SX_DRV=${NN_SX_DRV:-$(b "git+file://$REPO?rev=$SX_REV#nix-ninja")}
SX_TASK=${NN_SX_TASK:-$(b "git+file://$REPO?rev=$SX_REV#nix-ninja-task")}
S101=$D/sphinx; mkdir -p "$S101/source/build/pyvenv/bin" "$S101/source/docs/devel" "$S101/source/include/qom"
ln -sfn "$PYREAL/bin/python3" "$S101/source/build/pyvenv/bin/python3"
printf '#!%s\nimport sys\n' "$S101/source/build/pyvenv/bin/python3" > "$S101/source/build/pyvenv/bin/sphinx-build"
chmod +x "$S101/source/build/pyvenv/bin/sphinx-build"
printf '%s\n' 'try:' '    qemu_docdir' 'except NameError:' '    qemu_docdir = os.path.abspath(".")' \
  'try:' "    with open(os.path.join(qemu_docdir, '../VERSION')) as f:" '        version = f.readline()' \
  'except:' '    pass' "# '../NOT_READ' is named only here" > "$S101/source/docs/conf.py"
printf '11.1.2\n' > "$S101/source/VERSION"
: > "$S101/source/NOT_READ"
printf 'QOM\n===\n\n.. kernel-doc:: include/qom/x.h\n' > "$S101/source/docs/devel/qom.rst"
: > "$S101/source/include/qom/x.h"
cat > "$S101/source/build/build.ninja" <<NINJA
rule docs
  command = $CU/bin/env CONFDIR=/etc/qemu $S101/source/build/pyvenv/bin/sphinx-build -q -Dversion=11.1.2 -b html -d $S101/source/build/docs/manual.p $S101/source/docs $S101/source/build/docs/manual
build docs/docs.stamp: docs ../docs/conf.py | pyvenv/bin/sphinx-build
NINJA
sx_read() { # <driver> <task> <tag>: floor version header comment
  drive "$1" "$2" "$S101/source/build" docs/docs.stamp > "$D/sphinx.$3.json" \
    || { echo "NO ANSWER: the sphinx docs drive ($3) did not emit a derivation"; tail -3 "$S101/source/build/drive.err"; exit 2; }
  echo "$(input_entry "$D/sphinx.$3.json" ../docs/conf.py) $(input_entry "$D/sphinx.$3.json" ../VERSION) $(input_entry "$D/sphinx.$3.json" ../include/qom/x.h) $(input_entry "$D/sphinx.$3.json" ../NOT_READ)"
}
SX_HERE=$(sx_read "$NN" "$TASK" here) || { echo "$SX_HERE"; exit 2; }
SX_CTL=$(sx_read "$SX_DRV" "$SX_TASK" ctl) || { echo "$SX_CTL"; exit 2; }
read -r SX_FLOOR SX_VER SX_HDR SX_CMT <<EOT
$SX_HERE
EOT
read -r SXC_FLOOR SXC_VER SXC_HDR _ <<EOT
$SX_CTL
EOT
echo "sphinx reads floor=$SX_FLOOR version=$SX_VER header=$SX_HDR comment-only=$SX_CMT; control($SX_REV) floor=$SXC_FLOOR version=$SXC_VER header=$SXC_HDR"
if [ "${SX_FLOOR:-0}" -lt 1 ] || [ "${SXC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the docs task does not carry conf.py, so its counts are not readings"; exit 2
fi
if [ "${SXC_VER:-0}" -ge 1 ] || [ "${SXC_HDR:-0}" -ge 1 ]; then
  echo "NO ANSWER: $SX_REV already carries what conf.py or a directive names, so the fixture does not model the class"; exit 2
fi
if [ "${SX_VER:-0}" -lt 1 ] || [ "${SX_HDR:-0}" -lt 1 ]; then
  echo "FAIL: a sphinx run does not carry what conf.py opens or a directive names - qemu's docs edges fail at conf.py load"; exit 1
fi
if [ "${SX_CMT:-0}" -ge 1 ]; then
  echo "FAIL: a file named only in a conf.py comment was carried"; exit 1
fi

# ---- ARM 102: a computed include behind a header not generated yet --------
# MEASURED on qemu 11.1.2 (B at 8022656): 1,615 fallbacks put a computed
# include to `-MM`, which stopped at the quoted config-poison.h another edge
# had yet to write, so the scan's answer stood alone. Subject: the compile
# carries real.h, which only the preprocessor can name (`#include HDR(real)`
# stringified through two macros). The fallback now lists the absent header
# by its bare spelling and the driver drops it; a driver that keeps it fails
# to upload `gen.h`, so a subject drive that emits nothing is a FAIL. Floor:
# the compile carries inc/gen.h. Control: 2e048f6, the code before it.
MG_REV=$(git -C "$REPO" rev-parse "${NN_MG_REV:-2e048f6}") || exit 2
MG_DRV=${NN_MG_DRV:-$(b "git+file://$REPO?rev=$MG_REV#nix-ninja")}
MG_TASK=${NN_MG_TASK:-$(b "git+file://$REPO?rev=$MG_REV#nix-ninja-task")}
S102=$D/absentgen; mkdir -p "$S102/source/hw" "$S102/source/build/inc"
printf '#include "gen.h"\n#define STR(x) #x\n#define HDR(x) STR(x.h)\n#include HDR(real)\nint x;\n' > "$S102/source/hw/a.c"
: > "$S102/source/hw/real.h"
cat > "$S102/source/build/build.ninja" <<EOF
rule gen
  command = $CU/bin/touch \$out
rule cc
  command = $CC/bin/gcc -Iinc -I../hw -c \$in -o \$out
build inc/gen.h: gen
build a.o: cc ../hw/a.c || inc/gen.h
EOF
mg_read() { # <driver> <task> <tag>: floor real
  drive "$1" "$2" "$S102/source/build" a.o > "$D/absentgen.$3.json" || return 1
  echo "$(input_entry "$D/absentgen.$3.json" inc/gen.h) $(input_entry "$D/absentgen.$3.json" ../hw/real.h)"
}
MG_CTL=$(mg_read "$MG_DRV" "$MG_TASK" ctl) \
  || { echo "NO ANSWER: the absent generated header drive (ctl) did not emit a derivation"; tail -3 "$S102/source/build/drive.err"; exit 2; }
MG_HERE=$(mg_read "$NN" "$TASK" here) \
  || { echo "FAIL: a compile whose generated header is absent emits no derivation"; tail -4 "$S102/source/build/drive.err"; exit 1; }
read -r MG_FLOOR MG_REAL <<EOT
$MG_HERE
EOT
read -r MGC_FLOOR MGC_REAL <<EOT
$MG_CTL
EOT
echo "computed include behind an absent header floor=$MG_FLOOR real=$MG_REAL; control($MG_REV) floor=$MGC_FLOOR real=$MGC_REAL"
if [ "${MG_FLOOR:-0}" -lt 1 ] || [ "${MGC_FLOOR:-0}" -lt 1 ]; then
  echo "NO ANSWER: the compile does not carry gen.h, so its counts are not readings"; exit 2
fi
if [ "${MGC_REAL:-0}" -ge 1 ]; then
  echo "NO ANSWER: $MG_REV already carries real.h, so the fixture does not model the class"; exit 2
fi
if [ "${MG_REAL:-0}" -lt 1 ]; then
  echo "FAIL: a computed include behind a header not generated yet is not carried - its compile fails on the missing file"; exit 1
fi

# ---- ARM 103: what a task lost while its package still built --------------
# MEASURED 2026-12-22 by comparing 85 packages built on configuration B at
# ab4302f with nixpkgs' own builds of them, file by file; none of the four had
# failed anything. mesa's Rust libraries lacked the flags nixpkgs passes in
# NIX_RUSTFLAGS; pipewire's and wireplumber's pages lacked every graphviz
# image, `dot` not being on the task's PATH; qemu installed no HTML manual,
# its sphinx edge declaring only a stamp; and gobject-introspection's gir
# recorded `gitypes.h` for `girepository/gitypes.h`, its scanner being named
# only in meson's pickle, so its sources were placed as links. Negatives: a
# compile gets neither the flags nor `dot`. Control: d3f149f, the parent.
QL_REV=$(git -C "$REPO" rev-parse "${NN_QL_REV:-d3f149f}") || exit 2
QL_DRV=${NN_QL_DRV:-$(b "git+file://$REPO?rev=$QL_REV#nix-ninja")}
QL_TASK=${NN_QL_TASK:-$(b "git+file://$REPO?rev=$QL_REV#nix-ninja-task")}
S103=$D/quiet; QB=$S103/source/build; mkdir -p "$QB/tools" "$QB/meson-private" "$S103/source/src" "$S103/source/docs" "$S103/dot/bin"
printf '#!/bin/sh\nexit 0\n' > "$S103/dot/bin/dot"; chmod +x "$S103/dot/bin/dot"
QL_DOT=$(nix --extra-experimental-features "$FEAT" store add --name dot-fixture "$S103/dot")
[ -n "$QL_DOT" ] || { echo "NO ANSWER: nix store add produced no path for arm 103"; exit 2; }
for t in rustc doxygen sphinx-build g-ir-scanner; do cp "$S103/dot/bin/dot" "$QB/tools/$t"; done
printf 'pub fn f() {}\n' > "$S103/source/src/lib.rs"; printf 'int f(void){return 0;}\n' > "$S103/source/src/a.c"
printf 'GENERATE_HTML = YES\n' > "$QB/Doxyfile"; : > "$S103/source/docs/conf.py"
QL_DAT=$QB/meson-private/meson_exe_g-ir-scanner_$CL_SHA.dat
"$PYREAL/bin/python3" - "$QL_DAT" "$QB/tools/g-ir-scanner" <<'PY' || { echo "NO ANSWER: the arm 103 pickle was not written"; exit 2; }
import pickle, sys, types
m = types.ModuleType("mesonbuild.utils.core")
class ExecutableSerialisation: pass
ExecutableSerialisation.__module__ = m.__name__
m.ExecutableSerialisation = ExecutableSerialisation
sys.modules[m.__name__] = m
for parent in ("mesonbuild", "mesonbuild.utils"):
    sys.modules.setdefault(parent, types.ModuleType(parent))
e = ExecutableSerialisation()
e.cmd_args = [sys.argv[2], "--namespace=Q", "--output", "Q-1.0.gir", "../src/a.c"]
e.env = None
open(sys.argv[1], "wb").write(pickle.dumps(e, protocol=4))
PY
cat > "$QB/build.ninja" <<NINJA
rule rust
  command = $QB/tools/rustc --crate-type rlib --emit link=\$out \$in
rule cc
  command = $CC/bin/gcc -c \$in -o \$out
rule doxy
  command = $QB/tools/doxygen Doxyfile
rule sphinx
  command = $QB/tools/sphinx-build -q -b html -d docs/manual.p ../docs docs/manual
rule gir
  command = $MESON/bin/meson --internal exe --unpickle $QL_DAT
build libq.rlib: rust ../src/lib.rs
build a.o: cc ../src/a.c
build html: doxy Doxyfile
build docs/docs.stamp: sphinx ../docs/conf.py
build Q-1.0.gir: gir ../src/a.c
NINJA
ql_drive() { # <driver> <task> <tag> <target> <name>
  NIX_RUSTFLAGS="-g -C strip=none" DRIVE_EXTRA_PATH="$QL_DOT/bin" drive "$1" "$2" "$QB" "$4" > "$D/quiet-$5.$3.json" \
    || { echo "NO ANSWER: the $4 drive ($3) did not emit a derivation"; tail -3 "$QB/drive.err"; exit 2; }
}
ql_read() { # <driver> <task> <tag>: rust dot sphinx-dot tree gir | cc-rust cc-dot
  ql_drive "$1" "$2" "$3" libq.rlib rust; ql_drive "$1" "$2" "$3" a.o cc; ql_drive "$1" "$2" "$3" html doxy
  ql_drive "$1" "$2" "$3" docs/docs.stamp sphinx; ql_drive "$1" "$2" "$3" Q-1.0.gir gir
  echo "$(carries "$D/quiet-rust.$3.json" '"NIX_RUSTFLAGS"') $(carries "$D/quiet-doxy.$3.json" "\"PATH\".*${QL_DOT##*/}") $(carries "$D/quiet-sphinx.$3.json" "\"PATH\".*${QL_DOT##*/}") $(carries_outputs "$D/quiet-sphinx.$3.json" ':docs/manual') $(env_is_one "$D/quiet-gir.$3.json" NIX_NINJA_COPY_INPUTS) $(carries "$D/quiet-cc.$3.json" "NIX_RUSTFLAGS\\|${QL_DOT##*/}")"
}
QL_HERE=$(ql_read "$NN" "$TASK" here) || { echo "$QL_HERE"; exit 2; }
QL_CTL=$(ql_read "$QL_DRV" "$QL_TASK" ctl) || { echo "$QL_CTL"; exit 2; }
echo "quiet losses rustflags doxygen-dot sphinx-dot manual gir-copies | compile: $QL_HERE; control($QL_REV): $QL_CTL"
read -r Q1 Q2 Q3 Q4 Q5 Q_CC <<EOT
$QL_HERE
EOT
case "$QL_CTL" in
  "0 0 0 0 0 0") ;;
  *) echo "NO ANSWER: $QL_REV already carries one of the five, so the fixture does not model the class"; exit 2 ;;
esac
for q in "$Q1:NIX_RUSTFLAGS does not reach rustc" "$Q2:doxygen has no dot on its PATH" "$Q3:sphinx has no dot on its PATH" \
         "$Q4:the tree a sphinx run writes is not declared" "$Q5:a pickled g-ir-scanner places its sources as links"; do
  [ "${q%%:*}" -ge 1 ] || { echo "FAIL: ${q#*:}, so the package builds without what ninja gives it"; exit 1; }
done
if [ "$Q_CC" -ge 1 ]; then
  echo "FAIL: a compile carries the Rust flags or dot - its emission moved"; exit 1
fi

# ---- ARM 104: the type lists of the QML modules a compile imports ----------
# plasma-workspace 6.8.4's applets were built without the qmldir and the type
# list of the project's other modules; qmlcachegen exits 0 on that and leaves
# the functions that use them out of the compiled code. Other edges write the
# type lists, so the step must wait for them: for both in one deferral, or an
# edge is resolved once per module. The tool also looks for a type list
# beside the target of a qmldir that is a link, so the step's inputs are
# copies. Negative: a module in the tree that nothing imports. Control: arm
# 103's driver, which has no such reader.
S104=$D/qml; mkdir -p "$S104/build/tools" "$S104/src"
for m in one two unread; do
  mkdir -p "$S104/build/bin/org/$m"
  printf 'module org.%s\ntypeinfo %s.qmltypes\n' "$m" "$m" > "$S104/build/bin/org/$m/qmldir"
done
printf 'import org.one\nimport org.two\nOne {}\n' > "$S104/src/main.qml"
printf '#!/bin/sh\nexit 0\n' > "$S104/build/tools/qmlcachegen"; chmod +x "$S104/build/tools/qmlcachegen"
cat > "$S104/build/build.ninja" <<NINJA
rule touch
  command = touch \$out
rule qml
  command = $S104/build/tools/qmlcachegen --bare -I $S104/build/bin/ -o \$out \$in
build bin/org/one/one.qmltypes: touch
build bin/org/two/two.qmltypes: touch
build bin/org/unread/unread.qmltypes: touch
build main_qml.cpp: qml $S104/src/main.qml
NINJA
qml_read() { # <driver> <task> <tag>: qmldirs type-lists unread copies deferrals
  drive "$1" "$2" "$S104/build" main_qml.cpp > "$D/qml.$3.json" \
    || { echo "NO ANSWER: the qml drive ($3) did not emit a derivation"; tail -3 "$S104/build/drive.err"; exit 2; }
  python3 - "$D/qml.$3.json" <<'PY'
import json, sys
(d,) = json.load(open(sys.argv[1])).values()
got = {l.split(":")[1] for l in d["env"].get("NIX_NINJA_INPUTS", "").split() if ":" in l}
count = lambda *names: sum(f"bin/org/{n}" in got for n in names)
print(count("one/qmldir", "two/qmldir"), count("one/one.qmltypes", "two/two.qmltypes"),
      count("unread/qmldir", "unread/unread.qmltypes"), int("NIX_NINJA_COPY_INPUTS" in d["env"]), end=" ")
PY
  command grep -c 'deferred .* until the producer of' "$S104/build/drive.err" || true
}
QM_HERE=$(qml_read "$NN" "$TASK" here) || { echo "$QM_HERE"; exit 2; }
QM_CTL=$(qml_read "$QL_DRV" "$QL_TASK" ctl) || { echo "$QM_CTL"; exit 2; }
echo "qml qmldirs type-lists unread copies deferrals: $QM_HERE; control($QL_REV): $QM_CTL"
[ "$QM_CTL" = "0 0 0 0 0" ] || { echo "NO ANSWER: $QL_REV reads QML modules, so the fixture does not model the class"; exit 2; }
[ "$QM_HERE" = "2 2 0 1 1" ] || { echo "FAIL: a QML compile is not given copies of the two modules it imports, and only those, in one deferral"; exit 1; }

# ---- ARM 105: the program tar runs to compress ----------------------------
# kirigami 6.33.0's template edge runs tar by its full path with `-j`, and tar
# runs `bzip2`, which the command does not name: `bzip2: not found`. Negative:
# the same edge without the flag. Control: arm 103's driver.
BZ=$(px bzip2.bin); BZ=${BZ:-$(px bzip2)}; TAR=$(px gnutar)
[ -x "$BZ/bin/bzip2" ] || { echo "NO ANSWER: nixpkgs' bzip2 did not resolve, so arm 105 cannot run"; exit 2; }
S105=$D/tarbz; mkdir -p "$S105/build"
printf 'rule tar\n  command = %s/bin/tar -c $flags -f $out .\nbuild packed: tar\n  flags = -j\nbuild plain: tar\n' "$TAR" > "$S105/build/build.ninja"
tar_path() { # <driver> <task> <target>: PATH entries of bzip2
  DRIVE_EXTRA_PATH=$BZ/bin drive "$1" "$2" "$S105/build" "$3" > "$D/tarbz.json" \
    || { echo "NO ANSWER: the tar drive ($3) did not emit a derivation"; tail -3 "$S105/build/drive.err"; exit 2; }
  python3 -c 'import json, sys
(d,) = json.load(open(sys.argv[1])).values()
print(d["env"]["PATH"].split(":").count(sys.argv[2]))' "$D/tarbz.json" "$BZ/bin"
}
TZ_HERE=$(tar_path "$NN" "$TASK" packed) || { echo "$TZ_HERE"; exit 2; }
TZ_PLAIN=$(tar_path "$NN" "$TASK" plain) || { echo "$TZ_PLAIN"; exit 2; }
TZ_CTL=$(tar_path "$QL_DRV" "$QL_TASK" packed) || { echo "$TZ_CTL"; exit 2; }
echo "tar bzip2 on PATH: packed=$TZ_HERE plain=$TZ_PLAIN control($QL_REV)=$TZ_CTL"
[ "$TZ_CTL" = 0 ] || { echo "NO ANSWER: $QL_REV gives tar its compressor, so the fixture does not model the class"; exit 2; }
[ "$TZ_HERE$TZ_PLAIN" = 10 ] || { echo "FAIL: tar is not given the program that its flag names, and only then"; exit 1; }

echo "PASS: every reader's targets reach the emitted derivation, both ExternalProject arms fire, no non-step edge declares a tree, the scanner carries its compiler, composed cmake includes ride the task, a script's tools land on PATH, the vapigen .vapi is declared, qrc climbs ride make_dirs and on-disk generated members defer-then-bind with no self-deferral, generated qrcs bind through deferral, the copy directory and the EP source_dir are carried, the doxygen html tree is declared, a Qt step2 edge declares its final .prl or is refused, a registration bundle declares its implementation headers, a directory argument is read from the directory the command runs in, the katehighlightingindexer tree is declared, doxygen's XML directory and a made-then-archived directory are declared, meinproc carries its customization tree and the store paths it names, protoc_wrapper's include roots are never carried whole, an archive command naming gcc-ar carries the package that ships it and its bin on PATH, an autogen plan dir over the data-dir cap carries its include closure and not the dir, and a link carries the quoted objects, every @file its response files name, an ABS_PATH-spelled object and an undeclared later @file, qtwebengine's gn ExternalProject carries its configure inputs, composed source tree, and install dir, TableGen's include closure rides to fixpoint, XInclude parts ride, each resolved against its own document, rst include directives ride transitively, a gresource manifest's files ride from its own directory and --sourcedir, the package a python -m module names rides, a gtkdoc edge carries its source doc dir and header dirs and declares its reports, valac resolves a package against its vapidir and carries the .vapi, kdwsdl2cpp's -import-path root rides with its imported schemas, the sources a g-ir-scanner run names positionally ride, bare-named inputs, protoc imports, absolute filelist entries and node requires ride under a cd into the build dir, a protoc import found in the store is not carried as a climb, valac resolves an absolute --vapidir under a cd into the build dir, an ExternalProject build step declares the dir its cmake --build names and a non-step edge does not, an install step declares the last prefix its configure record names, a custom ExternalProject step declares the SOURCE_DIR it writes into, a shiboken edge carries the source headers its parse reaches and outputs and stamps the headers it writes, a g-ir-scanner edge carries the script its filter command runs, a perl command carries the directory it glues to -I, a python program named without .py carries the modules beside it, a python codegen's never-opened declared name is stamped and its undeclared write declared, a declared output configure already wrote is carried and copied in, the header libical's source generator writes is declared, a compile command with no depfile carries the header its source includes and a non-compiler's -c does not, the compiler a CC assignment names by bare name is on the task's PATH, the program a python script's subprocess variable holds is on the task's PATH, a rustc run carries the module files its crate root names, PERL5LIB reaches a perl task and no compile, a namespace package a python script imports rides, a path a cmake -P script hands to its own function rides, the directories a pickled argument climbs through to a carried input are created, the man tree a doxygen run writes is declared, the tools a gresource manifest's preprocess options run are on the task's PATH with the pixbuf loaders cache, the report a libsize.py run writes is declared, an include directory belongs to syncqt's edge alone, the mojom files a pickled parser run imports ride, capnp imports resolve through the import roots, and an -include-pch compile carries the header its .pch was built from, the preprocessor a pycparser script runs reaches the task with no preprocessor for a run without use_cpp, the public headers beside NetworkManager's property-info sources ride with the base class's and an absent header's staying off, the export list gen_dynamic_list.py writes is declared and a run naming no -o is refused, the header update_build_version.py writes is declared, a command whose quoted assignment holds spaces emits naming the program, the version header reaches a consumer of its stamp, a doxygen run behind env declares its man tree and hands it to a consumer of doc/html, the default of an environment lookup a python script runs is on the task's PATH, including behind gyp's cd, and a lookup with none carries nothing, the file a custom target's cmake script configures is declared and reaches a consumer of its stamp, a build-tree file a shell script tests by ./ path is carried, the in-tree interpreter a build-tree script names is carried, a module on a sys.path root composed from sys.argv[0] is carried, a no-op edge's outputs are declared by the edge that writes them and copied in, a cbindgen run carries the module files its crate root names, the qapi-features header qapi-gen writes is declared and reaches a consumer, a no-op edge no producer covers is a phony while one over a configured file keeps its task, the in-tree interpreter a build-tree script names is carried behind an absolute env, a macro include followed by a comment resolves through the command line's -D, a linker file named by -Xlinker in the rspfile is carried, a sphinx run carries what conf.py opens and its directives name, a computed include behind a header not generated yet is carried, and what a build lost while it passed is kept: the Rust flags, graphviz for a page's diagrams, the manual a sphinx run writes, copied sources for a pickled g-ir-scanner, the modules a QML compile imports, and the program tar runs to compress"
