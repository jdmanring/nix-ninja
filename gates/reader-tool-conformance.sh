#!/usr/bin/env bash
# What a tool really reads, against what the driver carries for it.
#
# A reader names files a command reads that no edge declares. Its rules were
# written from a manual or from memory and its tests from the same belief, so
# a wrong rule passed its own tests: swig's search order and bison's header
# name both did. Here the tool answers. Each case runs its command under
# strace in a tree with traps in it (a commented include, one name in two
# directories, a nested include, an author's name in Latin-1), then asks the
# driver for the derivation of the same edge. The edge declares only its main
# source.
#
#   PASS       every file each tool read is carried, and every file a
#              generator wrote is an output of its task
#   FAIL       a file the tool read or wrote is missing, or one it did not
#              read is carried, or the task has another key once its outputs
#              are on disk; the case and file are named
#   NO ANSWER  a tool, or the driver, did not run; or a tool read nothing
#              beyond what its edge declares, so its case tests nothing
#
# Carried and not read is a failure too, except in the cases LOOSE names: a
# missing input breaks the build, an extra one costs a rebuild. The implicit-input blanket is off,
# or it would carry everything. Configuration A, about a minute. Needs a
# daemon with builder-rpc-v0.
#
#   --case NAME    one case
#   NN_GATE_DRV, NN_GATE_TASK   directories holding bin/nix-ninja and
#                  bin/nix-ninja-task, instead of building them
#   NN_GATE_SRC    the tree whose driver is asked (default: this one). The
#                  control is 77a6eda: it fails, on swig and bison among others.
set -u
F='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
REPO=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
SRC=${NN_GATE_SRC:-$REPO}
b() { nice -n 10 nix build --cores "${NN_GATE_CORES:-8}" --extra-experimental-features "$F" --no-link --print-out-paths "$@"; }
NN=${NN_GATE_DRV:-$(b "$SRC#nix-ninja")} || { echo "NO ANSWER: the nix-ninja binary did not build"; exit 2; }
TASK=${NN_GATE_TASK:-$(b "$SRC#nix-ninja-task")} || { echo "NO ANSWER: the nix-ninja-task binary did not build"; exit 2; }
TOOLS=$(b --impure --expr "
  let f = builtins.getFlake \"git+file://$REPO?shallow=1\"; s = builtins.currentSystem; p = f.inputs.nixpkgs.legacyPackages.\${s};
  in p.buildEnv { name = \"conformance-tools\"; pathsToLink = [ \"/bin\" \"/libexec\" ]; ignoreCollisions = true;
    paths = map p.lib.getBin (with p; [ gcc coreutils bash gnugrep gnused gnutar findutils m4 patchelf strace python3 perl cmake
      swig bison flex protobuf flatbuffers capnproto nasm sassc libxslt libxml2 ])
      ++ [ p.glib.dev p.qt6.qtdeclarative f.inputs.nix.packages.\${s}.default ]; }") || { echo "NO ANSWER: the tools did not build"; exit 2; }
export NN TASK TOOLS F
exec "$TOOLS/bin/python3" - "$@" <<'PY'
import json, os, pathlib, re, shutil, subprocess, sys, tempfile

CASES = {}
# These carry every module beside the script, or read a comment as text.
LOOSE = {"swig", "gresource", "python", "perl"}
# Whether a document exists changes what this tool writes, so to ask is to
# read. It asks about the other files a resource file lists too, and writes the
# same bytes without them.
ASKS = {"qml": (".qml", ".js", ".mjs")}


def case(name, command, files, outs, writes=()):
    """files: path under the project -> text. The build dir is b/. The first
    file is the edge's declared input. writes: undeclared outputs, under b/."""
    CASES[name] = (command, files, outs, writes)


case("swig", "swig -python -Iinc -I../s/inc2 -o w.c $in", {
    "s/m.i": '%module m\n%include "sub/a.i"\n/* %include "no.i" */\n// %include "no.i"\n'
             '%import(module="q") "b.i"\n%include <sys.i>\n%include bare.i\n%include "twice.i"\n',
    "s/sub/a.i": '// \xe9\n%include "beside.i"\n%include "twice.i"\n', "s/sub/beside.i": "int beside;\n",
    "s/sub/twice.i": "int near;\n", "b/twice.i": "int cwd;\n", "s/inc2/twice.i": "int root;\n",
    "s/inc2/b.i": "%module b\n", "b/inc/sys.i": "int sys;\n", "s/inc2/bare.i": "int bare;\n",
    "s/no.i": "int no;\n"}, ["w.c", "m.py"])
case("bison", "bison -o y.tab.c --header=flag.h $in", {
    "s/y.y": '/* \xe9 */\n%header "own.h"\n%{ int yylex(void); void yyerror(const char*); %}\n%%\ns: \'a\';\n'},
    ["y.tab.c"], ["own.h"])
case("bison-plain", "bison -d -o y.tab.cc $in", {
    "s/y.y": "%{ int yylex(void); void yyerror(const char*); %}\n%%\ns: 'a';\n"}, ["y.tab.cc"], ["y.tab.hh"])
case("flex", "flex --header-file=flag.h -o l.c $in", {
    "s/l.l": '/* \xe9 */\n%option noyywrap header-file="own.h"\n%%\na return 1;\n'}, ["l.c"], ["own.h"])
case("protoc", "protoc -I ../s -Iinc --cpp_out=. $in", {
    "s/m.proto": 'syntax = "proto3";\nimport "a.proto"; // import "no.proto";\n/* import "no.proto"; */\n'
                 'import public "dir/b.proto";\nimport\n  \'q.proto\';\nmessage M { A a = 1; B b = 2; Q q = 3; }\n',
    "s/q.proto": 'syntax = "proto3"; message Q {}\n',
    "s/a.proto": '// \xe9\nsyntax = "proto3"; import "c.proto"; message A { C c = 1; }\n',
    "b/inc/c.proto": 'syntax = "proto3"; message C {}\n', "b/inc/a.proto": 'syntax = "proto3"; message Wrong {}\n',
    "s/dir/b.proto": 'syntax = "proto3"; message B {}\n', "s/no.proto": 'syntax = "proto3";\n'},
    ["m.pb.cc", "m.pb.h"])
case("flatc", "flatc --cpp -I ../s/inc -o . $in", {
    "s/m.fbs": 'include "a.fbs";\n// include "no.fbs";\ninclude "sub/b.fbs";\ntable M { a:A; b:B; }\nroot_type M;\n',
    "s/a.fbs": 'table A { x:int; }\n', "s/inc/a.fbs": 'table A { wrong:int; }\n', "s/no.fbs": "",
    "s/inc/sub/b.fbs": '// \xe9\ninclude "near.fbs";\ntable B { n:N; }\n', "s/inc/sub/near.fbs": "table N { x:int; }\n"},
    ["m_generated.h"])
case("capnp", "capnp compile -I../s/inc --src-prefix=../s -oc++:. $in", {
    "s/m.capnp": '@0xbf5147cbbecf40c1;\nusing A = import "a.capnp";\n# using N = import "no.capnp";\n'
                 'using B = import "/b.capnp";\nstruct M { a @0 :A.A; b @1 :B.B; }\n',
    "s/a.capnp": '@0xbf5147cbbecf40c2;\nstruct A { x @0 :Int32; }\n', "s/no.capnp": "@0xbf5147cbbecf40c4;\n",
    "s/inc/b.capnp": '# \xe9\n@0xbf5147cbbecf40c3;\nstruct B { x @0 :Data = embed "blob.bin"; }\n',
    "s/inc/blob.bin": "blob"}, ["m.capnp.c++", "m.capnp.h"])
case("nasm", "nasm -f elf64 -I../s/inc/ -DDEF='\"d.inc\"' -o m.o $in", {
    "s/m.asm": '%include "a.inc"\n; %include "no.inc"\n%define N "b.inc"\n%include N\n%include INA\n%include DEF\nsection .data\n'
               'lbl: incbin "blob.bin", 0, 1\n  INCBIN \'blob2.bin\'\n; incbin "no.bin"\n',
    "s/inc/d.inc": '%define LATER "e.inc"\n%include LATER\n', "s/inc/e.inc": "", "s/inc/blob2.bin": "y", "s/inc/no.bin": "",
    "s/inc/a.inc": '; \xe9\n%include "c.inc"\n%define INA "f.inc"\n', "s/inc/f.inc": "", "s/inc/b.inc": "", "s/inc/c.inc": "", "s/inc/no.inc": "",
    "s/inc/blob.bin": "x"}, ["m.o"])
case("sassc", "sassc -I ../s/inc $in m.css", {
    "s/m.scss": '@import "a", "sub/b";\n// @import "no";\n/* @import "no"; */\n@import url(x.css);\n',
    "s/_a.scss": '@import "c";\n', "s/inc/_c.scss": "x { y: z }\n", "s/sub/_b.scss": '@import "near";\n',
    "s/sub/near.scss": "n { m: o }\n", "s/no.scss": ""}, ["m.css"])
case("xinclude", "xsltproc --nonet --xinclude --path ../s/more -o o.txt ../s/s.xsl $in", {
    "s/d.xml": '<!DOCTYPE a SYSTEM "doc.dtd" [ <!ENTITY v SYSTEM "ent/version.xml"> <!ENTITY % p PUBLIC "-//x" "ent/p.ent"> %p; ]>'
               '<a xmlns:xi="http://www.w3.org/2001/XInclude"><xi:include href="sub/e.xml"/>'
               '<!-- <xi:include href="no.xml"/> --><xi:include href="t.txt" parse="text"/>&v;'
               '<xi:include href="gone/found.xml"/><![CDATA[<xi:include href="no.xml"/>]]></a>\n',
    "s/doc.dtd": "<!ELEMENT a ANY>\n", "s/ent/version.xml": "1.2", "s/ent/p.ent": "", "s/more/found.xml": "<w/>\n",
    "s/s.xsl": '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">'
               '<xsl:import href="base.xsl"/><xsl:output method="text"/></xsl:stylesheet>\n',
    "s/base.xsl": '<?xml version="1.0" encoding="ISO-8859-1"?><!-- \xe9 --><xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">'
                  '<xsl:include href="more.xsl"/></xsl:stylesheet>\n',
    "s/more.xsl": '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"/>\n',
    "s/sub/e.xml": '<?xml version="1.0" encoding="ISO-8859-1"?><!-- \xe9 --><e xmlns:xi="http://www.w3.org/2001/XInclude"><xi:include href="f.xml"/></e>\n',
    "s/sub/f.xml": "<f/>\n", "s/t.txt": "t\n", "s/no.xml": "<n/>\n"}, ["o.txt"])
case("stylesheet", "xsltproc --nonet -o o.txt ../s/s.xsl $in", {
    "s/d.xml": '<a xmlns:xi="http://www.w3.org/2001/XInclude"><xi:include href="no.xml"/></a>\n', "s/no.xml": "<n/>\n",
    "s/s.xsl": '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">'
               '<xsl:include href="sub/one.xsl"/><xsl:template match="/">x</xsl:template></xsl:stylesheet>\n',
    "s/sub/one.xsl": '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">'
                     "<xsl:import href='two.xsl'/></xsl:stylesheet>\n",
    "s/sub/two.xsl": '<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"/>\n'}, ["o.txt"], ["o.txt"])
case("gresource", "glib-compile-resources --sourcedir=../s/data --sourcedir=. --target=r.c --generate-source $in", {
    "s/r.gresource.xml": '<?xml version="1.0" encoding="ISO-8859-1"?><!-- \xe9 --><gresources><gresource prefix="/x"><file>a.txt</file><!-- <file>no.txt</file> -->'
                         '<file alias="z">sub/b.txt</file></gresource></gresources>\n',
    "s/data/a.txt": "a\n", "s/data/sub/b.txt": "b\n", "s/data/no.txt": ""}, ["r.c"])
case("gcc", "gcc -I ../s/inc -iquote ../s/q -DCFG='\"cfg.h\"' -c $in -o m.o", {
    "s/m.c": '#include "a.h"\n#include CFG\n#if 0\n#include "no.h"\n#endif\n#  include \\\n  <sys.h>\n'
             '#if __has_include("maybe.h")\n#include "maybe.h"\n#endif\n#include "q.h"\nint x;\n',
    "s/a.h": '// \xe9\n#include "sub/b.h"\n', "s/sub/b.h": '#include "near.h"\n', "s/sub/near.h": "", "s/inc/near.h": "#error wrong\n",
    "s/inc/unused.h": "", "s/inc/cfg.h": "", "s/inc/sys.h": "", "s/inc/maybe.h": "", "s/q/q.h": ""}, ["m.o"])
case("assembler", "gcc -I ../s/inc -Wa,-I../s/more -c $in -o m.o", {
    "s/x.S": '/* \xe9 */\n#include "c.h"\n.include "m.inc"\n# .include "no.inc"\nx: .incbin "blob.bin", 1\n',
    "s/inc/c.h": "", "s/inc/m.inc": '.include "n.inc"\n', "s/m.inc": ".error \"wrong\"\n", "s/more/n.inc": ".set q,1\n",
    "s/more/blob.bin": "ab\n", "s/inc/no.inc": ""}, ["m.o"])
case("inline-asm", "gcc -I ../s/inc -c $in -o m.o", {
    "s/x.c": '__asm__(".section .rodata\\n.incbin \\"blob.bin\\"\\n");\nint x;\n', "s/inc/blob.bin": "ab\n", "s/inc/no.bin": ""}, ["m.o"])
case("python", "python3 -B $in o.txt", {
    "s/g.py": 'import os, sys, pathlib\nfrom pathlib import Path\nfrom pkg import a\nimport side\n# import no\n'
              'HERE = Path(__file__).resolve().parent\nD = os.path.dirname(os.path.abspath(__file__))\n'
              'def load():\n    x = (HERE / "sub" / "u.in").read_text()\n    y = open(D + "/v.in").read()\n'
              '    return x + y + pathlib.Path(__file__).with_name("w.in").read_text()\nload()\n'
              'open(sys.argv[1], "w").write(open(os.path.join(os.path.dirname(__file__), "t.in")).read())\n',
    "s/pkg/__init__.py": "", "s/pkg/a.py": "# -*- coding: latin-1 -*- \xe9\nfrom . import b\nfrom .c import X\n", "s/pkg/b.py": "", "s/pkg/c.py": "X = 1\n",
    "s/side.py": "import json\n", "s/no.py": "", "s/t.in": "t\n",
    "s/sub/u.in": "u\n", "s/v.in": "v\n", "s/w.in": "w\n"}, ["o.txt"])
case("perl", "perl -I../s/lib $in o.txt", {
    "s/g.pl": 'use strict; use A::B; # use No;\nrequire "x.pl";\nopen(my $f, ">", $ARGV[0]); print $f "x"; close $f;\n',
    "s/lib/A/B.pm": "# \xe9\npackage A::B; use C; 1;\n", "s/lib/C.pm": "package C; 1;\n", "s/lib/x.pl": "1;\n",
    "s/lib/No.pm": "1;\n"}, ["o.txt"])
case("cmake-script", "cmake -DS=../s -DO=o.h -P $in", {
    "s/g.cmake": '# \xe9\ninclude("${CMAKE_CURRENT_LIST_DIR}/f.cmake")\n# include("${CMAKE_CURRENT_LIST_DIR}/no.cmake")\n'
                 'file(READ "${CMAKE_CURRENT_LIST_DIR}/data.txt" X)\n'
                 'file(STRINGS ${CMAKE_CURRENT_LIST_DIR}/lines.txt Y REGEX "a")\nset(D "${CMAKE_CURRENT_LIST_DIR}/sub")\n'
                 'file(COPY "${D}/c1.txt" ${D}/c2.txt DESTINATION copied)\nfile(SHA256 "${D}/h.txt" H)\nconfigure_file("${CMAKE_CURRENT_LIST_DIR}/t.in" "${O}")\n'
                 'configure_file("${CMAKE_CURRENT_LIST_DIR}/t.in" "${CMAKE_CURRENT_LIST_DIR}/../b/side.h")\n',
    "s/f.cmake": "", "s/no.cmake": "", "s/data.txt": "d\n", "s/t.in": "t\n",
    "s/lines.txt": "a\n", "s/sub/c1.txt": "1", "s/sub/c2.txt": "2", "s/sub/h.txt": "h"}, ["o.h", "side.h"])
case("shell", "sh $in o.txt", {
    "s/g.sh": '# \xe9\nd=$(dirname "$0")\n. "$d/lib.sh"\n# . "$d/no.sh"\ncat "$d/data.txt" "$(dirname "$0")/e.txt" "${0%/*}/f.txt" > "$1"\n'
              'top=$(cd "$(dirname "$0")/.." && pwd)\ncat "${top}/s/sub/g.txt" >> "$1"\nsh "$d/run.sh" >> "$1"\n: > "$d/../b/side.txt"\n',
    "s/run.sh": 'cat "`dirname $0`/r.txt"\n', "s/r.txt": "r\n",
    "s/e.txt": "e\n", "s/f.txt": "f\n", "s/sub/g.txt": "g\n", "s/more.sh": ":\n",
    "s/lib.sh": '. "$d/more.sh"\n', "s/no.sh": "", "s/data.txt": "d\n"}, ["o.txt", "side.txt"])
case("shell-cwd", "cd ../s && sh $in ../b/o.txt", {
    "s/g.sh": '# cp -r no $1\nT=$(mktemp -d)\ncat one.txt sub/two.txt pages/*.txt > "$1"\ncp -R gtk/* "$T"\n'
              'cp -r assets/ plain "$T" && cp one.txt "$T"\nsh tools/run.sh >> "$1"\nrm -rf "$T"\n',
    "s/tools/run.sh": "# \xe9\ncat three.txt\n", "s/one.txt": "1\n", "s/sub/two.txt": "2\n", "s/three.txt": "3\n",
    "s/pages/p.txt": "p\n", "s/gtk/widgets/w": "w\n", "s/assets/a.svg": "a\n", "s/assets/in/b.svg": "b\n",
    "s/plain/c": "c\n", "s/no/x": "", "s/sub/no.txt": ""}, ["o.txt"])

case("shell-pack", "cd ../s && sh $in ../b/o.txt", {
    "s/g.sh": 'T=$(mktemp -d)\ntar -cf "$T/a.tar" packed\nfind found -type f -exec cat {} + > "$1"\nrm -rf "$T"\n',
    "s/packed/in/a": "a\n", "s/found/b": "b\n", "s/no/c": ""}, ["o.txt"])
case("shell-cd", "cd ../s && sh $in ../b/o.txt", {
    "s/g.sh": 'o=$(pwd)/$1\ncat *.txt > "$o"\ncd "$(dirname "$0")/deep" && cat one.dat more/*.dat >> "$o"\n',
    "s/a.txt": "a\n", "s/a.no": "", "s/deep/one.dat": "1\n", "s/deep/more/two.dat": "2\n", "s/deep/no.dat": ""}, ["o.txt"])
case("python-cwd", "cd ../s && python3 $in ../b/o.txt", {
    "s/g.py": 'import sys\n# open("no.txt")\ntext = open("data/one.txt").read() + open(\'./two.txt\').read()\nopen(sys.argv[1], "w").write(text)\n',
    "s/data/one.txt": "1\n", "s/two.txt": "2\n", "s/no.txt": ""}, ["o.txt"])
case("python-lists", "cd ../s && python3 $in ../b/o.txt", {
    "s/g.py": 'import glob, os, sys\nnames = [os.path.join("all", n) for n in sorted(os.listdir("all"))] + glob.glob("some/*.txt")\n'
              'open(sys.argv[1], "w").write("".join(open(n).read() for n in names))\n',
    "s/all/a": "a\n", "s/some/b.txt": "b\n", "s/no/c.txt": ""}, ["o.txt"])

case("qml", "$TOOLS/libexec/qmlcachegen -I none -I q -I alt -i q/org/app/qmldir --resource r.qrc --resource-path /m.qml -o m.cpp $in", {
    "s/m.qml": 'import QtQml; import org.lib as L\n// import org.no\nQtObject { property L.Thing t; function f(): int { return t.size } }\n',
    "b/r.qrc": '<RCC><qresource prefix="/"><file alias="m.qml">../s/m.qml</file><file alias="Own.qml">../s/Own.qml</file><file>no.png</file></qresource></RCC>\n',
    "s/Own.qml": "import QtQml\nQtObject {}\n", "b/no.png": "",
    "b/q/org/app/qmldir": "module org.app\ntypeinfo app.qmltypes\ndepends org.no\n",
    "b/q/org/lib/qmldir": "# \xe9\nmodule org.lib\ntypeinfo lib.qmltypes\ndepends org.dep\nimport org.more\noptional import org.no\nThing 1.0 Thing.qml\nUnused 1.0 Unused.qml\n",
    "b/q/org/lib/Thing.qml": "import QtQml\nimport org.deep\nQtObject { property int size: 1 }\n",
    "b/q/org/lib/Unused.qml": "import QtQml\nQtObject {}\n", "b/alt/org/lib/qmldir": "module org.lib\n",
    "b/q/org/dep/qmldir": "module org.dep\n", "b/q/org/more/qmldir": "module org.more\n",
    "b/q/org/deep/qmldir": "module org.deep\ntypeinfo deep.qmltypes\n", "b/q/org/no/qmldir": "module org.no\n",
    **{f"b/q/org/{m}/{m}.qmltypes": "import QtQuick.tooling 1.2\nModule {}\n" for m in ("app", "lib", "deep")}}, ["m.cpp"])

NN, TASK, TOOLS, FEAT = (os.environ[k] for k in ("NN", "TASK", "TOOLS", "F"))
ASKED = re.compile(r'^\S*\s*(?:\[pid\s+\d+\] )?access\("([^"]+)", \w+\) = 0$')
OPENED = re.compile(r"^\S*\s*(?:\[pid\s+\d+\] )?open(?:at|at2)?\(.*\) = \d+<([^>]+)>")


def entries(env, key, build):
    """The build-tree paths a derivation's list names, `store:path[:...]`."""
    out = set()
    for t in env.get(key, "").split():
        parts = t.split(":")
        p = parts[1] if len(parts) > 1 else parts[0]
        out.add(os.path.normpath(os.path.join(build, p)))
    return out


def run(name, root):
    command, files, outs, writes = CASES[name]
    build = root / "b"
    for p, text in files.items():
        (root / p).parent.mkdir(parents=True, exist_ok=True)
        (root / p).write_text(text, encoding="latin-1")
    build.mkdir(exist_ok=True)
    first = "../" + next(iter(files))
    command = command.replace("$in", first).replace("$TOOLS", TOOLS)
    (build / "build.ninja").write_text(f"rule r\n  command = {command}\nbuild {' '.join(outs)}: r {first}\n")
    env = {"PATH": f"{NN}/bin:{TASK}/bin:{TOOLS}/bin", "HOME": str(root), "NIX_NINJA_TASK": f"{TASK}/bin/nix-ninja-task",
           "NIX_CONFIG": f"experimental-features = {FEAT}", "NIX_NINJA_IMPLICIT_INPUTS_LIMIT": "0"}
    ask = lambda: subprocess.run([f"{NN}/bin/nix-ninja", "-t", "drv", outs[0]], cwd=build, env=env, capture_output=True, text=True)
    drv = ask()
    if drv.returncode:
        return None, f"the driver did not emit: {drv.stderr.strip()[-300:]}"
    (denv,) = [d["env"] for d in json.loads(drv.stdout).values()]
    carried, delivered = entries(denv, "NIX_NINJA_INPUTS", build), entries(denv, "NIX_NINJA_OUTPUTS", build)
    # The driver ran first and left the tree alone; now the tool itself.
    before = {p for p in root.rglob("*") if p.is_file()}
    log = root / "strace"
    t = subprocess.run(["strace", "-f", "-qq", "-y", "-e", "trace=open,openat,openat2" + ",access" * (name in ASKS), "-o", str(log), "sh", "-c", command],
                       cwd=build, env=env, capture_output=True, text=True)
    if t.returncode:
        return None, f"the tool failed (rc={t.returncode}): {(t.stderr or t.stdout).strip()[-300:]}"
    lines = log.read_text(errors="replace").splitlines()
    read = {pathlib.Path(m[1]) for l in lines if (m := OPENED.match(l))}
    read |= {pathlib.Path(os.path.normpath(build / m[1])) for l in lines
             if (m := ASKED.match(l)) and m[1].endswith(ASKS.get(name, ()))}
    read = {p for p in read if p in before} - {(root / next(iter(files)))}
    wrote = {p for p in root.rglob("*") if p.is_file()} - before - {log}
    if not read and not writes:
        return None, "the tool read nothing beyond its declared input"
    unwritten = [w for w in writes if build / w not in wrote]
    if unwritten:
        return None, f"the tool did not write {unwritten}, so the case is wrong"
    has = lambda p, s: any(str(q) in s for q in (p, *p.parents))
    rel = lambda ps: " ".join(sorted(str(p.relative_to(root)) for p in ps))
    missing = {p for p in read if not has(p, carried)}
    lost = {build / w for w in writes if not has(build / w, delivered)}
    extra = {root / p for p in files if str(root / p) in carried} - read - {root / next(iter(files))}
    bad = []
    # The outputs are on disk now, as before any second run.
    log.unlink()
    if (again := ask()).stdout != drv.stdout: bad.append(f"another key once the outputs exist (rc={again.returncode})")
    if missing: bad.append(f"read, not carried: {rel(missing)}")
    if lost: bad.append(f"written, not delivered: {rel(lost)}")
    if extra and name not in LOOSE: bad.append("carries what the tool does not read")
    return not bad, "; ".join(bad + [f"{len(read)} read, {len(wrote)} written"] + ([f"carried, not read: {rel(extra)}"] if extra else []))


def main(argv):
    names = [argv[1]] if len(argv) == 2 and argv[0] == "--case" else list(CASES) if not argv else None
    if names is None or any(n not in CASES for n in names):
        print(f"usage: reader-tool-conformance.sh [--case NAME]; cases: {' '.join(CASES)}"); return 2
    os.environ["PATH"] = f"{TOOLS}/bin"
    failed, unanswered = [], []
    for n in names:
        # Under a project directory of its own: a reader keeps to the tree
        # whose first path component the build dir shares.
        root = pathlib.Path(tempfile.mkdtemp(prefix="nn-conform-")).resolve()
        try:
            ok, why = run(n, root)
        finally:
            if os.environ.get("KEEP") != "1": shutil.rmtree(root)
        print(f"  {'ok       ' if ok else 'NO ANSWER' if ok is None else 'FAIL     '} {n}: {why}")
        if ok is None: unanswered.append(n)
        elif not ok: failed.append(n)
    if failed: print(f"FAIL: the driver and the tool disagree about what is read or written: {' '.join(failed)}"); return 1
    if unanswered: print(f"NO ANSWER: {' '.join(unanswered)}"); return 2
    print(f"PASS: the driver carries every file {len(names)} real tool runs read and delivers what they write"); return 0


sys.exit(main(sys.argv[1:]))
PY
