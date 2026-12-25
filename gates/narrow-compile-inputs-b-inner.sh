# shellcheck shell=bash
# Runs INSIDE the derivation, on configuration B (see narrow-compile-inputs-b.sh).
# One fixture, three drives of the compile `use.o`: head driver with the switch
# off, head with it on, base with it on. Each reads the compile's derivation
# from the task record the driver writes after the merge (emitted.v1). A fourth
# drive, head with the switch on, builds the program `suite.cbc` and reads the
# driver's own count of compiles kept whole.
#
# NO `env -i`: scrubbing NIX_BUILD_TOP would put the driver on configuration A.
set -uo pipefail
mkdir -p "${out:?}"
: "${NN_BASE:?base driver}" "${NN_HEAD:?head driver}"
[ -n "${NIX_BUILD_TOP:-}" ] || { echo "NO ANSWER: not inside a build, so this is not configuration B" > "$out/verdict"; exit 0; }

{
  mk() {
    local dir=$1
    rm -rf "$dir"
    mkdir -p "$dir/build" "$dir/src"
    printf '#include "used.h"\nint u(void){return U;}\nint main(void){return u() - 4;}\n' > "$dir/src/use.c"
    # ONE edge writes the read header and an unread sibling (one producer, one
    # output each), ANOTHER edge writes an unread header alone (a producer the
    # narrowed compile must stop naming).
    cat > "$dir/build/build.ninja" <<'NINJA'
rule genpair
  command = sh -c 'printf "#define U 4\n" > used.h && printf "#define X 5\n" > unused.h'
rule genone
  command = sh -c 'printf "#define Y 6\n" > other.h'
rule ccdepI
  command = gcc -I. -MD -MF $out.d -c $in -o $out
  depfile = $out.d
  deps = gcc
build used.h unused.h: genpair
build other.h: genone
build use.o: ccdepI ../src/use.c || used.h unused.h other.h
rule linkdep
  command = : && gcc -Wl,--dependency-file=$out.d $in -o $out
  depfile = $out.d
  deps = gcc
build suite.cbc: linkdep use.o
NINJA
  }

  # drive DRIVER KNOB: prints the recorded drv path of use.o, or NOOBJ when
  # the drive exits 0 without placing the object; the driver's own stderr
  # goes to the log (a failed build registers no $out).
  drive() {
    local f dir="$PWD/fx"
    mk "$dir"
    rm -rf "$NIX_BUILD_TOP/.nix-ninja-state"
    ( cd "$dir/build" \
      && env NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 NIX_NINJA_REALISE_AT_TASK=0 \
         NIX_NINJA_NARROW_COMPILE_INPUTS="$2" \
         NIX_NINJA_TASK="$(command -v nix-ninja-task)" \
         "$1" use.o >&2 ) || { echo "DRIVE FAILED ($1 knob=$2)" >&2; return 0; }
    [ -s "$dir/build/use.o" ] || { echo NOOBJ; return 0; }
    for f in "$NIX_BUILD_TOP"/.nix-ninja-state/*/emitted.v1; do
      [ -f "$f" ] || continue
      tr '\0' ' ' < "$f" | awk -F'\t' '{
        m = split($1, o, " ")
        for (i = 1; i <= m; i++) { n = split(o[i], k, "/"); if (k[n] == "use.o") { print $2; break } }
      }'
    done
    return 0
  }

  # A LINK THAT WRITES A DEPFILE IS NO COMPILE. CMake links with
  # `: && cc -Wl,--dependency-file=...`, which puts the link on the arm
  # narrowing runs on; counted there, each one read as a compile kept whole
  # for a shell operator (63 of mbedtls's steps). The program's name matters:
  # one that is plainly a link product never reaches that arm, and mbedtls's
  # 63 are its test suites, named like `test_suite_aes.cbc`. Prints the
  # driver's own clause for a drive of `suite.cbc`, or nothing when the
  # driver printed none.
  link_clause() {
    local dir="$PWD/fx"
    mk "$dir"
    rm -rf "$NIX_BUILD_TOP/.nix-ninja-state"
    ( cd "$dir/build" \
      && env NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 NIX_NINJA_NARROW_COMPILE_INPUTS=1 \
         NIX_NINJA_TASK="$(command -v nix-ninja-task)" \
         "$NN_HEAD" suite.cbc 2>&1 ) > "$PWD/prog.log"
    [ -x "$dir/build/suite.cbc" ] || { echo "DRIVE FAILED (suite.cbc)" >&2; tail -20 "$PWD/prog.log" >&2; return 0; }
    grep -o 'narrowing walked [0-9]* task(s) and dropped [0-9]* input(s), [0-9]* kept whole' "$PWD/prog.log" | tail -1
  }

  # carries DRV NAME: 1 when the drv's NIX_NINJA_INPUTS names build path NAME.
  carries() { grep -c ":$2:" "$1" 2>/dev/null | awk '{print ($1 > 0) ? 1 : 0}'; }

  off=$(drive "$NN_HEAD" 0)
  on=$(drive "$NN_HEAD" 1)
  ctl=$(drive "$NN_BASE" 1)
  echo "drv off $off"
  echo "drv on  $on"
  echo "drv ctl $ctl"
  if [ "$on" = NOOBJ ]; then
    echo "VERDICT BROKEN (the narrowed drive exited 0 and placed no use.o)"; exit 0
  fi
  for v in "$off" "$on" "$ctl"; do
    if [ -z "$v" ] || [ "$(printf '%s\n' "$v" | wc -l)" -ne 1 ] || [ ! -f "$v" ]; then
      echo "VERDICT NO-ANSWER (a drive recorded no single derivation for use.o)"; exit 0
    fi
  done
  row() { printf '%s used=%s unused=%s other=%s\n' "$1" "$(carries "$2" used.h)" "$(carries "$2" unused.h)" "$(carries "$2" other.h)"; }
  row OFF "$off"; row ON "$on"; row CTL "$ctl"
  # Producers are counted, not named: every task drv is called ninja-build.
  # NIX_NINJA_REALISE_AT_TASK=0 above keeps them in the derivation, which by
  # default names a built input by its store path and not by its producer.
  # Off and base name two (the pair edge and other.h's edge); narrowed, only
  # the pair edge, which still writes the read used.h.
  producers() { grep -o '/nix/store/[a-z0-9]*-[^"]*[.]drv' "$1" | sort -u | wc -l; }
  echo "PRODUCERS off=$(producers "$off") on=$(producers "$on") ctl=$(producers "$ctl")"
  if [ "$(row OFF "$off")" != "OFF used=1 unused=1 other=1" ] || [ "$(row CTL "$ctl")" != "CTL used=1 unused=1 other=1" ] \
     || [ "$(producers "$off")" -ne 2 ] || [ "$(producers "$ctl")" -ne 2 ]; then
    echo "VERDICT NO-ANSWER (the switch-off or base drive does not carry all three headers, so the fixture cannot show a drop)"
  elif [ "$(row ON "$on")" = "ON used=1 unused=0 other=0" ] && [ "$(producers "$on")" -eq 1 ]; then
    clause=$(link_clause)
    echo "LINK ${clause:-no clause}"
    case $clause in
      "narrowing walked 1 task(s) and dropped 2 input(s), 0 kept whole") echo "VERDICT NARROWED" ;;
      "") echo "VERDICT NO-ANSWER (the drive of suite.cbc printed no narrowing clause)" ;;
      *) echo "VERDICT COUNTED-A-LINK" ;;
    esac
  else
    echo "VERDICT NOT-NARROWED"
  fi
} 2>&1 | tee "$out/verdict"
