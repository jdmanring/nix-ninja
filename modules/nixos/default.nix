{ self, ... }:
{
  flake.nixosModules.default = import ./host.nix { nixInput = self.inputs.nix; };

  perSystem = {
    nixosTests.nix-build-hello = import ./tests/nix-build-hello.nix;
    nixosTests.nix-build-header = import ./tests/nix-build-header.nix;
    nixosTests.nix-build-multi-source = import ./tests/nix-build-multi-source.nix;
    nixosTests.nix-build-shared-lib = import ./tests/nix-build-shared-lib.nix;
    nixosTests.nix-build-run-script = import ./tests/nix-build-run-script.nix;
    nixosTests.nix-build-dynamic-deps = import ./tests/nix-build-dynamic-deps.nix;
    # The generated-header class. Every other test here builds a target whose
    # every input exists before the build starts; this one does not, which is
    # the case three separate defects hid in.
    nixosTests.nix-build-generated-header = import ./tests/nix-build-generated-header.nix;
    # THE CMAKE ROUTE HAD NO GATE, which is how three CMake defects reached a
    # distribution round in one day: example-cmake-hello had been unbuildable
    # on main for some time and nothing ran it. This covers the route AND the
    # order-only generated-header shape on it.
    nixosTests.nix-build-cmake-order-only-header =
      import ./tests/nix-build-cmake-order-only-header.nix;
    nixosTests.nix-build-fortran-module-recursive =
      import ./tests/nix-build-fortran-module-recursive.nix;
    nixosTests.nix-build-dotdot-source-include =
      import ./tests/nix-build-dotdot-source-include.nix;
    # The output-derivation route handing back more than one file: a phony
    # target's files collected, and `cmake --install` into one output.
    nixosTests.nix-build-cmake-collect = import ./tests/nix-build-cmake-collect.nix;
    nixosTests.nix-build-cmake-named-try-compile =
      import ./tests/nix-build-cmake-named-try-compile.nix;
    nixosTests.nix-build-cmake-named-try-compile-cached-configure =
      import ./tests/nix-build-cmake-named-try-compile-cached-configure.nix;
    nixosTests.nix-build-fortran-c-interface =
      import ./tests/nix-build-fortran-c-interface.nix;
    nixosTests.nix-build-cmake-install = import ./tests/nix-build-cmake-install.nix;
    nixosTests.nix-build-meson-install = import ./tests/nix-build-meson-install.nix;
  };
}
