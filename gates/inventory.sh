#!/usr/bin/env bash
# DOES gates/README.md LIST EVERY GATE, WITH WHAT EACH ONE NEEDS?
#
# The table is written from the scripts, so it cannot name a gate that is gone
# or miss one that arrived: the question is the script's own first sentence, and
# what it needs follows from the workflow file. The job that runs gates on a
# push installs nothing, so a gate in it needs only a clone.
#
#   gates/inventory.sh           compare the table in gates/README.md
#   gates/inventory.sh --write   write it
#
#   PASS       the table is what the scripts say
#   FAIL       it is not; run with --write
#   NO ANSWER  the page, the workflow or the scripts cannot be read
set -uo pipefail
ROOT=$(cd "$(dirname "$0")" && while [ ! -f Cargo.toml ] && [ "$PWD" != / ]; do cd ..; done; pwd)
cd "$ROOT" || exit 2
python3 -I - "${1:-}" <<'PY'
import pathlib, re, sys

mode = sys.argv[1]
if mode not in ("", "--write"):
    print("usage: gates/inventory.sh [--write]"); sys.exit(2)
page = pathlib.Path("gates/README.md")
ci = pathlib.Path(".github/workflows/ci.yml")
gates = sorted(pathlib.Path("gates").glob("*.sh"))
if not (page.is_file() and ci.is_file() and gates):
    print("NO ANSWER: gates/README.md, the workflow or the scripts are missing"); sys.exit(2)
in_ci = set(re.findall(r"^\s*check ([\w-]+\.sh)", ci.read_text(), re.M))

NAMES = {"cmake": "CMake", "cpack": "CPack", "qt": "Qt", "nix": "Nix", "externalproject": "ExternalProject",
         "externalproject's": "ExternalProject's", "externalprojects": "ExternalProjects", "cmake's": "CMake's",
         "kwsys": "KWSys", "gcc": "GCC", "tu": "TU", "url": "URL", "python": "Python", "meson": "Meson", "meson's": "Meson's", "llvm's": "LLVM's", "opencv's": "OpenCV's"}

def question(text):
    words = []
    for line in text.splitlines()[1:]:
        if line.startswith("# shellcheck"):
            words = []  # what stood above a directive explains the directive
            continue
        if not line.startswith("# "):
            break
        words.append(line[2:].strip())
    s = re.split(r"(?<=[.?])\s", " ".join(words) + " ")[0].strip().rstrip(".:,")

    def quiet(m):
        w = m.group(0)
        if not w.isupper() or re.search(r"[_/.]|^-", w):
            return NAMES.get(w, w)
        return NAMES.get(w.lower(), w.lower())

    # Headers open in capitals, which reads as shouting in a table. Quoted
    # text, flags, variables and file names keep their spelling.
    parts = re.split(r"(`[^`]*`)", s)
    s = "".join(t if t.startswith("`") else re.sub(r"[^\s,;:()]+", quiet, t) for t in parts)
    s = re.sub(r"\b([Cc]onfiguration|on) ([ab])\b(?=[\s,.(:]|$)(?! [a-z])", lambda m: f"{m[1]} {m[2].upper()}", s)
    first = s.split()[0]
    if re.fullmatch(r"[a-z]+", first):
        s = s[0].upper() + s[1:]
    return s.replace("|", "\\|")

rows = ["| gate | what it asks | needs |", "|---|---|---|"]
for g in gates:
    t = g.read_text()
    q = question(t)
    if not q:
        print(f"NO ANSWER: {g} opens with no sentence"); sys.exit(2)
    rows.append(f"| `{g.name}` | {q} | {'a clone' if g.name in in_ci else 'Nix'} |")
missing = in_ci - {g.name for g in gates}
if missing:
    print("FAIL: the workflow runs", ", ".join(sorted(missing)), "which is not in gates/"); sys.exit(1)
table = "\n".join(rows) + "\n"
begin, end = "<!-- inventory -->\n", "<!-- /inventory -->\n"
s = page.read_text()
if begin not in s or end not in s:
    print("NO ANSWER: gates/README.md has no inventory markers"); sys.exit(2)
a, b = s.index(begin) + len(begin), s.index(end)
if mode == "--write":
    page.write_text(s[:a] + table + s[b:]); print(f"wrote {len(gates)} gates"); sys.exit(0)
if s[a:b] != table:
    print("FAIL: gates/README.md does not match the scripts; run gates/inventory.sh --write"); sys.exit(1)
print(f"PASS: gates/README.md lists every gate ({len(gates)}, {len(in_ci)} on every push)")
PY
