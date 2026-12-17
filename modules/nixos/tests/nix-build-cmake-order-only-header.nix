{ self, pkgs, lib, ... }@args:

import ./nix-build.nix {
  flakeOutput = "example-cmake-order-only-header";
  inputsFrom = [ pkgs.example-cmake-order-only-header ];
  cmdline = "app";
  expectedStdout = "generated-4.1.0";
} args
