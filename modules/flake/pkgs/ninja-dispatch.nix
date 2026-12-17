# The ninja both builders hand CMake as `CMAKE_MAKE_PROGRAM`, mkCMakePackage
# directly and mkMesonPackage through `NINJA`, which meson passes on to the
# CMake it runs to look up a dependency. CMake's configure-time try-compiles
# (cmTC_* targets) run under real ninja: nix-ninja in NIX_NINJA_DRV mode
# submits the outer output, and a probe's submission makes the build's own
# one a refused duplicate. Probe targets go to ninja, everything else to
# nix-ninja.
{ writeShellScript, ninja, nix-ninja }:

writeShellScript "nn-cmake-dispatch" ''
  for a in "$@"; do
    case "$a" in
      cmTC_*) exec ${ninja}/bin/ninja "$@" ;;
    esac
  done
  exec ${nix-ninja}/bin/nix-ninja "$@"
''
