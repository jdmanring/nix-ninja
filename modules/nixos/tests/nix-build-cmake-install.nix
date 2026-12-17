{ self, pkgs, lib, ... }@args:

import ./nix-build.nix {
  flakeOutput = "example-cmake-install";
  inputsFrom = [ pkgs.example-cmake-install ];
  # See nix-build-cmake-order-only-header.nix.
  extraCachedPaths = [ pkgs.example-cmake-install.dispatchNinja ];
  cmdline = "bin/hello";
  expectedStdout = "Hello from the installed CMake example!";
} args
