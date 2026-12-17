{ self, pkgs, lib, ... }@args:

import ./nix-build.nix {
  # The named-target try_compile in the configure derivation
  # (`useConfigureCache`), where nix-ninja has no daemon to build with and
  # aborted the probe.
  flakeOutput = "example-cmake-named-try-compile-cached-configure";
  inputsFrom = [ pkgs.example-cmake-named-try-compile-cached-configure ];
  cmdline = "hello";
  expectedStdout = "built after a named-target try_compile";
} args
