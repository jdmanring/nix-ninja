# The ninja both builders hand CMake as `CMAKE_MAKE_PROGRAM`, mkCMakePackage
# directly and mkMesonPackage through `NINJA`, which meson passes on to the
# CMake it runs to look up a dependency. meson calls it itself only for
# `--version` and its `-t` tools (restat, cleandead, compdb, clean), which
# nix-ninja answers. CMake builds through it only at configure time: both
# builders' build phases run nix-ninja by name, never through this script,
# so every build those phases send here is a configure-time one, a cmTC_*
# try_compile or a project try_compile with a target of its own
# (FortranCInterface's VerifyFortranC), and it runs under real ninja. A
# caller's own phase that builds through it (`meson compile`, a graph edge
# running `cmake --build` on this build dir) also gets real ninja. In
# the ninja derivation nix-ninja would run under NIX_NINJA_DRV and submit
# the probe as the derivation's one output, refusing the build's own as a
# duplicate; in a configure derivation it has no daemon to build with.
# nix-ninja still answers what does not build: `--version`, which meson
# probes and CMake reads to choose the generator's features, and the `-t`
# tools.
{ writeShellScript, ninja, nix-ninja }:

writeShellScript "nn-cmake-dispatch" ''
  for a in "$@"; do
    case "$a" in
      -t|-t?*|--version) exec ${nix-ninja}/bin/nix-ninja "$@" ;;
    esac
  done
  exec ${ninja}/bin/ninja "$@"
''
