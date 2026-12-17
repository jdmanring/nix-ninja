{ self, pkgs, lib, ... }@args:

import ./nix-build.nix {
  flakeOutput = "example-cmake-collect";
  inputsFrom = [ pkgs.example-cmake-collect ];
  # See nix-build-cmake-order-only-header.nix.
  extraCachedPaths = [ pkgs.example-cmake-collect.dispatchNinja ];
  cmdline = "hello";
  expectedStdout = "Hello dynamic derivations!";
} args
