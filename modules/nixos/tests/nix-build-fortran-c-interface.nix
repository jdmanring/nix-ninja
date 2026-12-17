{ self, pkgs, lib, ... }@args:

import ./nix-build.nix {
  # FortranCInterface_VERIFY() at configure time: a project try_compile
  # whose target (VerifyFortranC) needs a dyndep file, built by real ninja.
  flakeOutput = "example-fortran-c-interface";
  inputsFrom = [ pkgs.example-fortran-c-interface ];
  cmdline = "app";
  expectedStdout = "fortran/c interface verified";
} args
