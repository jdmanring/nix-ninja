# shellcheck shell=bash
# Sourced by the four compare-*.sh harnesses: a subject built through
# mkRecursivePackage in throwaway stores of its own, so that what a store
# already holds is chosen by the harness and not by the machine.
#
# Each store is a chroot store (`nix build --store DIR`) run by the invoking
# user, with the sandbox on. The host's daemon and cache.nixos.org supply the
# toolchain. Neither can supply a task of the subject: every C and C++ source
# writes this run's nonce into a section of its object. A comment would change
# the compile and leave the object the same byte for byte, and a store that had
# linked those objects before would then answer the link.
#
#   NN_REV      driver revision (default HEAD; by revision, never by path)
#   NN_SUBJECT  nixpkgs attribute whose .src is the subject (default zlib);
#               a CMake project that needs no library
#   NN_INPUTS   build tools the subject needs, as Nix (`pkgs.python3`)
#   NN_TARGET   CMake target to build (default zlib)
#   NN_EDIT     file to edit, relative to the source root (default adler32.c)
#   NN_JOBS     max-jobs of every build (default 4)
#   KEEP=1      keep the scratch directory
# The sourcing script sets `set -uo pipefail` and calls scratch_setup.

FEAT='nix-command flakes dynamic-derivations ca-derivations recursive-nix'
no_answer() { echo "NO ANSWER: $*" >&2; exit 2; }
now() { date +%s.%N; }
secs() { awk -v a="$1" -v b="$2" 'BEGIN{printf "%.3f", b-a}'; }

scratch_setup() {
  REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
  REV=$(git -C "$REPO" rev-parse "${NN_REV:-HEAD}") || exit 2
  SUBJECT=${NN_SUBJECT:-zlib}
  TARGET=${NN_TARGET:-zlib}
  EDIT=${NN_EDIT:-adler32.c}
  JOBS=${NN_JOBS:-4}
  FLAKE="git+file://$REPO?rev=$REV"
  PKGS="(import (builtins.getFlake \"$FLAKE\").inputs.nixpkgs { system = builtins.currentSystem; overlays = [ (builtins.getFlake \"$FLAKE\").overlays.internal ]; })"
  W=$(mktemp -d "${TMPDIR:-/tmp}/nn-scratch-XXXXXX") || exit 2
  trap scratch_cleanup EXIT
  # The pinned nix runs every build, so a host nix of another version is not
  # a term of the result.
  local p
  p=$(host "(builtins.getFlake \"$FLAKE\").inputs.nix.packages.\${builtins.currentSystem}.nix-cli") \
    || no_answer "the pinned nix did not build"
  NIX=$p/bin/nix
  [ -x "$NIX" ] || no_answer "no nix in $p"
  SRC=$(host "$PKGS.$SUBJECT.src") && [ -n "$SRC" ] || no_answer "$SUBJECT.src did not build"
  NONCE=$(date +%s%N)
  LOAD=$(cut -d' ' -f1-3 /proc/loadavg)
}

machine() {  # the record's description of where it was taken
  python3 -I -c 'import json, sys
cpus, kernel, nix, jobs, start, end = sys.argv[1:]
print(json.dumps({"cpus": int(cpus), "kernel": kernel, "nix": nix, "max_jobs": int(jobs), "load_average_at_start": start, "load_average_at_end": end}))' \
    "$(nproc)" "$(uname -r)" "$("$NIX" --version)" "$JOBS" "$LOAD" "$(cut -d' ' -f1-3 /proc/loadavg)"
}

scratch_cleanup() {
  if [ "${KEEP:-}" = 1 ]; then echo "kept $W" >&2; return; fi
  # Store paths are read-only, so the tree is made writable first.
  chmod -R u+w "$W" 2>/dev/null
  rm -rf "$W"
}

host() {  # host <expression> -> out path, built by the host's own nix
  nix build --extra-experimental-features "$FEAT" --impure --no-link --print-out-paths --expr "$1" 2>/dev/null | tail -1
}

unpack() {  # unpack <dest>: the subject's source, writable, nonce in every C/C++ file
  mkdir -p "$1"
  if [ -d "$SRC" ]; then cp -R "$SRC"/. "$1"/; else tar -xf "$SRC" -C "$1" --strip-components=1; fi
  chmod -R u+w "$1"
  [ -f "$1/$EDIT" ] || no_answer "$EDIT is not in $SUBJECT's source"
  # shellcheck disable=SC2016
  find "$1" -type f \( -name '*.c' -o -name '*.cc' -o -name '*.cpp' -o -name '*.cxx' \) \
    -exec sh -c 'n=$1; shift; for f; do printf "\n__asm__(\".pushsection .nn_scratch; .quad %s; .popsection\");\n" "$n" >> "$f"; done' sh "$NONCE" {} +
}

in_store() {  # in_store <root> <nix arguments>: the pinned nix on that store
  local root=$1; shift
  # Settings of the harness and none of the machine's nix.conf, which can name
  # features and builders this nix or this store does not have.
  mkdir -p "$W/conf"
  cat > "$W/conf/nix.conf" <<CONF
experimental-features = $FEAT
sandbox = true
require-sigs = false
extra-system-features = recursive-nix
substituters = ${SUBSTITUTERS:-daemon https://cache.nixos.org}
max-jobs = $JOBS
cores = $JOBS
CONF
  env -u NIX_CONFIG -u NIX_REMOTE NIX_CONF_DIR="$W/conf" NIX_USER_CONF_FILES='' "$NIX" --store "$root" "$@"
}

# edit_source <dir>: one more function in the edited file, so its object changes
# and the link has to run. After a comment the object is the same byte for byte
# and the driver rightly skips a link that ninja repeats.
edit_source() {
  printf '\nint nn_scratch_%s(void);\nint nn_scratch_%s(void) { return 1; }\n' "$NONCE" "$NONCE" >> "$1/$EDIT"
}

# prime <root> <expression>...: everything a package needs and nothing of the
# package, so that no clock covers fetching a toolchain.
prime() {
  local root=$1 e d inputs; shift
  for e; do
    d=$(in_store "$root" eval --impure --raw --expr "($e).drvPath" 2>"$W/eval.log") \
      || no_answer "the subject does not evaluate: $(tail -1 "$W/eval.log")"
    in_store "$root" derivation show "$d" 2>/dev/null > "$W/drv.json" || no_answer "cannot read $d"
    python3 -I - "$W/drv.json" > "$W/inputs" <<'PY' || no_answer "cannot read the inputs of $d"
import json, sys
d = json.load(open(sys.argv[1]))
d = d.get("derivations", d)
(drv,) = d.values()
inputs = drv.get("inputs", {}).get("drvs", drv.get("inputDrvs", {}))
for path, spec in inputs.items():
    path = path if path.startswith("/") else "/nix/store/" + path
    outs = spec["outputs"] if isinstance(spec, dict) else spec
    print(path + "^" + ",".join(outs))
PY
    mapfile -t inputs < "$W/inputs"
    in_store "$root" build --no-link "${inputs[@]}" >"$W/prime.log" 2>&1 \
      || no_answer "the toolchain did not reach the scratch store: $(tail -1 "$W/prime.log")"
  done
}

driver_expr() {  # driver_expr <source dir> [extra cmake flags]
  # preConfigure of the builder is kept; the flags ride in the environment
  # CMake reads, because the builder sets cmakeFlags itself.
  printf '%s' "let pkgs = $PKGS; in pkgs.mkRecursivePackage {
    name = \"scratch-$SUBJECT\";
    src = builtins.path { path = $1; name = \"scratch-src\"; };
    target = \"$TARGET\";
    nativeBuildInputs = [ ${NN_INPUTS:-} ];
    install = \"mkdir -p \$out && touch \$out/built\";
    ${2:+CFLAGS = \"$2\"; CXXFLAGS = \"$2\";}
  }"
}

plain_expr() {  # plain_expr <source dir>: the same package on real ninja
  printf '%s' "let pkgs = $PKGS; in pkgs.stdenv.mkDerivation {
    name = \"scratch-plain-$SUBJECT\";
    src = builtins.path { path = $1; name = \"scratch-src\"; };
    nativeBuildInputs = [ pkgs.cmake pkgs.ninja ${NN_INPUTS:-} ];
    cmakeFlags = [ \"-GNinja\" ];
    ninjaFlags = [ \"$TARGET\" ];
    installPhase = \"mkdir -p \$out && touch \$out/built\";
  }"
}

# The task derivations a log says were built, one path a line. A dynamic
# twin ends in .drv.drv and is not a task.
built_tasks() {
  command grep -oE "building '[^']*-ninja-build(-[^'/]*)?\.drv'" "$1" \
    | cut -d"'" -f2 | command grep -v '\.drv\.drv$' | sort -u
}

# split_probes <root> <list> <tasks out> <probes out>: CMake names each
# try_compile directory at random, so every configure makes its probes anew;
# they are counted apart. A derivation that cannot be read is no answer.
split_probes() {
  local d
  : > "$3"; : > "$4"
  while IFS= read -r d; do
    [ -f "$1$d" ] || no_answer "$1$d is gone before it was read"
    if command grep -q cmTC_ "$1$d"; then echo "$d" >> "$4"; else echo "$d" >> "$3"; fi
  done < "$2"
}

# labels <root> <list>: the output each task is named after, which stays the
# same when its derivation does not. A compile's ends in .o.
labels() {
  local d l
  while IFS= read -r d; do
    l=$(sed -nE '1s/^[^[]*\[\("([^"]+)".*/\1/p' "$1$d")
    [ -n "$l" ] || no_answer "no output name in $1$d"
    echo "$l"
  done < "$2" | sort > "$W/labels" || exit 2
  [ -z "$(uniq -d "$W/labels")" ] || no_answer "two tasks are named after one output: $(uniq -d "$W/labels" | head -1)"
  cat "$W/labels"
}
# names_edit <object>...: whether each is the edited file's object, by name.
names_edit() {
  local o
  [ $# -gt 0 ] || return 1
  for o; do case $o in *"${EDIT##*/}.o") ;; *) return 1 ;; esac; done
}
objects() { command grep -c '\.o$' "$1" || true; }

# finished <root> <list>: "<drv> <output path>..." for each derivation whose
# outputs the store holds. An unfinished one is refused with a message that
# says so; any other refusal is no answer rather than "unfinished".
finished() {
  local d o
  while IFS= read -r d; do
    if o=$(in_store "$1" path-info --offline "$d^*" 2>"$W/finished.err" </dev/null); then
      echo "$d $(printf '%s' "$o" | sort | tr '\n' ' ')"
    elif ! command grep -qE "$UNFINISHED" "$W/finished.err"; then
      no_answer "asking about $d: $(tail -1 "$W/finished.err")"
    fi
  done < "$2"
}
UNFINISHED='cannot operate on output .* of the unbuilt derivation'
