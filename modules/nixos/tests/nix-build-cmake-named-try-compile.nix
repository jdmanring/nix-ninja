{ self, pkgs, lib, ... }@args:

import ./nix-build.nix {
  # A configure-time try_compile of a project with a target of its own
  # reaches CMAKE_MAKE_PROGRAM under NIX_NINJA_DRV. Run by nix-ninja, it
  # submitted the probe as the derivation's output and the build's own
  # submission was refused as a duplicate.
  flakeOutput = "example-cmake-named-try-compile";
  inputsFrom = [ pkgs.example-cmake-named-try-compile ];
  cmdline = "hello";
  expectedStdout = "built after a named-target try_compile";
} args
