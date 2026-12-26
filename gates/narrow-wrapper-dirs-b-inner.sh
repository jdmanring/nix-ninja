# shellcheck shell=bash
# Runs INSIDE the derivation, on configuration B (see narrow-wrapper-dirs-b.sh).
# One fixture, three drives of the compile `use.o`, each from no state. A
# drive that builds prints the compile's derivation from the task record the
# driver writes (emitted.v1); one that fails prints FAILED and leaves its log.
#
# NO `env -i`: scrubbing NIX_BUILD_TOP would put the driver on configuration A.
set -uo pipefail
mkdir -p "${out:?}"
: "${NN_BASE:?base driver}" "${NN_HEAD:?head driver}" "${NN_DEP:?dependency}"
[ -n "${NIX_BUILD_TOP:-}" ] || { echo "NO ANSWER: not inside a build, so this is not configuration B" > "$out/verdict"; exit 0; }

{
  # The premise: the dependency's directory reaches the compiler through the
  # wrapper's variable and through nothing on the command line.
  case " ${NIX_CFLAGS_COMPILE:-} " in
    *" -isystem $NN_DEP/include "*) ;;
    *) echo "VERDICT NO-ANSWER (NIX_CFLAGS_COMPILE does not name $NN_DEP/include)"; exit 0 ;;
  esac

  mk() {
    local dir=$1
    rm -rf "$dir"
    mkdir -p "$dir/build" "$dir/src"
    printf '#include <dep.h>\nint main(void){return DEP - 4;}\n' > "$dir/src/use.c"
    cat > "$dir/build/build.ninja" <<'NINJA'
rule gen
  command = sh -c 'printf "#define MADE 4\n" > made.h'
rule genun
  command = sh -c 'printf "#define X 5\n" > unused.h'
rule ccdepI
  command = gcc -I. -MD -MF $out.d -c $in -o $out
  depfile = $out.d
  deps = gcc
build made.h: gen
build unused.h: genun
build use.o: ccdepI ../src/use.c || made.h unused.h
NINJA
  }

  # drive TAG DRIVER KNOB
  drive() {
    local f dir="$PWD/fx"
    mk "$dir"
    rm -rf "$NIX_BUILD_TOP/.nix-ninja-state"
    ( cd "$dir/build" \
      && env NIX_NINJA_IMPLICIT_INPUTS_LIMIT=0 NIX_NINJA_REALISE_AT_TASK=0 \
         NIX_NINJA_NARROW_COMPILE_INPUTS="$3" \
         NIX_NINJA_TASK="$(command -v nix-ninja-task)" \
         "$2" use.o ) > "$PWD/$1.log" 2>&1 || { echo FAILED; return 0; }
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

  # carries DRV NAME: 1 when the drv's NIX_NINJA_INPUTS names build path NAME.
  carries() { grep -c ":$2:" "$1" 2>/dev/null | awk '{print ($1 > 0) ? 1 : 0}'; }

  off=$(drive off "$NN_HEAD" 0)
  on=$(drive on "$NN_HEAD" 1)
  ctl=$(drive ctl "$NN_BASE" 1)
  echo "off $off"
  echo "on  $on"
  echo "ctl $ctl"
  for v in "$off" "$on"; do
    case $v in
      FAILED|NOOBJ) continue ;;
    esac
    if [ -z "$v" ] || [ "$(printf '%s\n' "$v" | wc -l)" -ne 1 ] || [ ! -f "$v" ]; then
      echo "VERDICT NO-ANSWER (a drive that built recorded no single derivation for use.o)"; exit 0
    fi
  done
  row() { printf '%s made=%s unused=%s\n' "$1" "$(carries "$2" made.h)" "$(carries "$2" unused.h)"; }
  case $off in
    FAILED|NOOBJ)
      echo "VERDICT NO-ANSWER (the switch-off drive did not build, so the fixture is not a compile that works)"
      tail -15 "$PWD/off.log"; exit 0 ;;
  esac
  row OFF "$off"
  if [ "$(row OFF "$off")" != "OFF made=1 unused=1" ]; then
    echo "VERDICT NO-ANSWER (the switch-off drive does not carry both generated headers, so the fixture cannot show a drop)"; exit 0
  fi
  # The control: the base narrows, never looks in the wrapper's directories,
  # drops made.h and its compile cannot find it.
  if [ "$ctl" != FAILED ] || ! grep -q 'made\.h: No such file or directory' "$PWD/ctl.log"; then
    echo "VERDICT NO-ANSWER (the base driver with the switch on did not fail for made.h, so the fixture does not hold the defect)"
    tail -15 "$PWD/ctl.log"; exit 0
  fi
  echo "CTL failed for made.h"
  case $on in
    FAILED|NOOBJ)
      echo "VERDICT NOT-WALKED (the narrowed drive did not build use.o)"
      tail -15 "$PWD/on.log"; exit 0 ;;
  esac
  row ON "$on"
  clause=$(grep -o 'narrowing walked [0-9]* task(s) and dropped [0-9]* input(s), [0-9]* kept whole' "$PWD/on.log" | tail -1)
  echo "CLAUSE ${clause:-none}"
  if [ "$(row ON "$on")" = "ON made=1 unused=0" ] \
     && [ "$clause" = "narrowing walked 1 task(s) and dropped 1 input(s), 0 kept whole" ]; then
    echo "VERDICT WALKED"
  elif [ "$(carries "$on" made.h)" = 1 ]; then
    echo "VERDICT KEPT-WHOLE"
  else
    echo "VERDICT NOT-WALKED"
  fi
} 2>&1 | tee "$out/verdict"
