# Returns a NixOS test module that strictly exercises the Nix build of an
# output of nix-ninja flake.
#
# It starts the VM with the flake inputs and inputs to the output derivation
# cached, so the Nix build can run offline and only builds the derivation and
# nothing more.

# Output name it should `nix build ${self}#${flakeOutput}`.
{ flakeOutput
# Inputs of packages it should cache in the VM /nix/store.
, inputsFrom
# Cmdline to run binary from built outPath.
, cmdline
# Expected stdout from the binary it builds.
, expectedStdout
# Whether the built binary is an INSTALLED copy whose RPATH must name no step
# output (`ninja-build-*`): the task rewrites an installation to find its own
# libraries through $ORIGIN.
, noStepOutputRpath ? false
}:

{ self, pkgs, lib, ... }:
let
  # Filtered (allowlisted) copy of the flake for the VM to build from, so the
  # test derivation only depends on files that affect what it builds —
  # changes to e.g. README or CI config don't invalidate the tests. The
  # allowlist must cover everything the in-VM `nix build` evaluates,
  # producing filesets identical to the ones the flake modules construct
  # (same contents → same store paths → the prebuilt closures cached in the
  # VM still match).
  flakeSrc = lib.fileset.toSource {
    root = ../../..;
    fileset = self.inputs.globset.lib.globs ../../.. [
      "flake.nix"
      "flake.lock"
      "modules/**"
      "Cargo.lock"
      "**/Cargo.toml"
      "**/*.rs"
      "deny.toml"
    ];
  };

  # Note: no `lib.subtractLists inputsFrom` here (unlike `pkgs.mkShell`, where
  # this pattern comes from): comparing derivations forces their `outPath`,
  # and the `inputsFrom` derivations are content-addressed, so that would
  # require the ca-derivations feature on the host evaluator. The examples
  # never appear in their own input lists anyway.
  mergeInputs = name:
    lib.flatten (lib.catAttrs name inputsFrom);

  # Extracted from `pkgs.mkShell` to capture the closure of inputs of a
  # derivation. I'd like to use `<drv>.inputDerivation` but getting an error
  # from Nix@2.30 atm:
  #
  # ```sh
  # error: derivation names are allowed to end in '.drv' only if they produce a
  # single derivation file
  # ```
  inputsClosure = pkgs.stdenv.mkDerivation {
    name = "inputs-for-${flakeOutput}";
    buildInputs = mergeInputs "buildInputs";
    nativeBuildInputs = mergeInputs "nativeBuildInputs";
    propagatedBuildInputs = mergeInputs "propagatedBuildInputs";
    propagatedNativeBuildInputs = mergeInputs "propagatedNativeBuildInputs";

    phases = [ "buildPhase" ];

    buildPhase = ''
      export >> "$out"
    '';
  };

in {
  nodes.machine = {
    virtualisation = {
      # Closures that are made available to VM, these cache all inputs & flake
      # inputs so that during the NixOS test it only needs to build the dynamic
      # derivation.
      # A builder's `dispatchNinja` reaches its derivation as a store path
      # inside a string (`cmakeFlags`, `NINJA`), which the *BuildInputs walk
      # above cannot see, so the VM would have to build it offline. Cached as
      # a PATH rather than added to an input list: a `writeShellScript`
      # output is a FILE, and stdenv SOURCES a non-directory input as a setup
      # hook, which runs it.
      # The builders' `NIX_NINJA_SCAN_SRC`, the unpacked source the dynamic
      # tasks scan, is the same: a derivation attribute no input list names.
      # Building it needs stdenvNoCC, which the VM cannot bootstrap offline.
      additionalPaths = [
        inputsClosure
      ] ++ lib.concatMap (p: lib.optional (p ? dispatchNinja) p.dispatchNinja) inputsFrom
        ++ lib.concatMap (p: lib.optional (p ? NIX_NINJA_SCAN_SRC) p.NIX_NINJA_SCAN_SRC) inputsFrom
        ++ (builtins.attrValues self.inputs);

      # With nothing set the guest gets 1024 MiB and runs with panic_on_oom.
      # A run at that size panicked during the build with the `nix` process
      # holding about 510 MiB and one compiler about 220 MiB. The peak is not
      # measured, so this is headroom over that reading, not a derived bound.
      memorySize = 2048;
    };

    environment.systemPackages = with pkgs; [
      git
      nix-ninja
      nix-ninja-task
      # For the RPATH assertion in the test script below.
      patchelf
    ];

    nix.package = self.inputs.nix.packages.${pkgs.stdenv.hostPlatform.system}.nix;

    nix.extraOptions = ''
      experimental-features = nix-command flakes dynamic-derivations ca-derivations recursive-nix
      extra-system-features = builder-rpc-v0
    '';
  };

  testScript = ''
    start_all()

    result = machine.succeed("nix build --print-out-paths ${flakeSrc}#${flakeOutput}").strip()
    binary = f"{result}/${cmdline}"
    out = machine.succeed(binary)
    assert "${expectedStdout}" in out

    # THE ARTIFACT, NOT ONLY ITS OUTPUT. Every test here built a binary, ran
    # it and checked stdout; none looked at what was linked into it. A
    # mutation replacing compute_new_rpath wholesale - returning an RPATH of
    # one EMPTY entry, which the loader reads as the current directory -
    # survived the entire suite, and the binary still printed the right
    # string. Running successfully on the build machine is exactly what a
    # wrong RPATH does.
    #
    # Two properties, each a defect this project has actually shipped or
    # nearly shipped:
    #   - no empty element      an empty entry means `.` to the loader
    #   - every entry in /nix/store, or $ORIGIN-relative
    #                           a surviving /build/... entry means the
    #                           rewrite did not happen at all
    #
    # THIS ASSERTED "no $ORIGIN" AND THAT WAS CHANGED ON EVIDENCE, so the
    # reason is here rather than in a commit nobody will find. The old rule
    # was that $ORIGIN is relative to an output which moves into the store,
    # so it resolved somewhere else at link time. That is true and does not
    # make removing it safe: the entry is what CMake keeps as its RECORD, and
    # `file(RPATH_CHANGE)` looks for it as an entry sequence and REFUSES the
    # install outright when it is gone. abseil-cpp, openexr and libjpeg-turbo
    # all failed to install libraries this project had rewritten. A stale
    # relative entry inside our own output is inert; a missing record is
    # fatal, and CMake's own install rewrite is what removes the entry
    # properly.
    #
    # An empty element stays FORBIDDEN and is not the same case. CMake pads
    # its build RPATH with empty entries to reserve space for that rewrite,
    # so they exist in a build tree - but the rewrite consumes the whole
    # reservation, and a package with no such rewrite never had padding. So a
    # DELIVERED artifact has none either way, and one here means a
    # current-directory search was shipped.
    rpath = machine.execute(f"patchelf --print-rpath {binary}")
    if rpath[0] == 0:
        entries = [e for e in rpath[1].strip().split(":") if e != ""]
        raw = rpath[1].strip()
        if raw:
            assert "" not in raw.split(":"), f"empty RPATH element (a cwd search): {raw!r}"
            for e in entries:
                assert e.startswith("/nix/store") or e.startswith(
                    "$ORIGIN"
                ), f"RPATH entry neither in the store nor $ORIGIN-relative: {e!r} in {raw!r}"
  '' + lib.optionalString noStepOutputRpath ''

    rpath = machine.succeed(f"patchelf --print-rpath {binary}").strip()
    assert "-ninja-build-" not in rpath, f"installed binary loads from a step output: {rpath!r}"
  '';
}
