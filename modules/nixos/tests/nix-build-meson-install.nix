{ self, pkgs, lib, ... }@args:

import ./nix-build.nix {
  flakeOutput = "example-meson-install";
  inputsFrom = [ pkgs.example-meson-install ];
  cmdline = "bin/main";
  expectedStdout = "Hello shared-lib example!";
  noStepOutputRpath = true;
} args
