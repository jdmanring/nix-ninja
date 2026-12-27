{ self, inputs, lib, ... }:
{
  flake.overlays.internal = self: super:
    let
      craneLib = inputs.crane.mkLib self;

      src = lib.fileset.toSource {
        root = ../../.;
        fileset = inputs.globset.lib.globs ../../. [
          "Cargo.lock"
          "**/Cargo.toml"
          "**/*.rs"
        ];
      };

      # The Cargo git dependencies, mapped from a URL substring to the flake
      # input holding their checkout (see the inputs' comment in flake.nix).
      cargoGitDeps = {
        "github.com/nix-community/harmonia" = inputs.harmonia;
        "github.com/hinshun/n2" = inputs.n2;
      };

      # Vendor the Cargo git dependencies from their locked flake inputs
      # instead of letting crane fetch them with `builtins.fetchGit`, which
      # needs network access at evaluation time.
      #
      # TODO: An alternative that would keep Cargo.lock as the single source
      # of truth (no per-dep flake input, no rev-sync check): vendor the old
      # way on the outside, ship the built vendor dir into the offline NixOS
      # test VMs via `additionalPaths`, and have the inside evaluation take it
      # through an overridable flake input (`nix build --override-input
      # cargo-vendor-dir path:<dir> ...`). The catch is that with
      # input-addressed derivations, the inside evaluation (vendor dir passed
      # in) and the outside evaluation (vendor dir computed) produce different
      # drv hashes for nix-ninja and everything downstream, so the VM would
      # rebuild the whole workspace instead of reusing the cached binaries.
      # This works out only if the derivation producing the vendor dir
      # content-addresses its output: then the output path depends solely on
      # the vendored contents, both evaluations realise the same store path,
      # and the downstream drvs coincide again.
      cargoVendorDir = craneLib.vendorCargoDeps {
        inherit src;
        overrideVendorGitCheckout = ps: drv:
          let
            p = lib.head ps;
            # `source` looks like "git+https://…?branch=…#<rev>".
            lockedRev = lib.last (lib.splitString "#" p.source);
            matches = lib.filterAttrs (infix: _: lib.hasInfix infix p.source) cargoGitDeps;
            input = lib.head (lib.attrValues matches);
          in
          lib.throwIf (matches == { }) ''
            Cargo git dependency ${p.source} has no flake input in
            `cargoGitDeps` (modules/flake/overlays.nix); add one so it can be
            vendored without network access.
          ''
            (lib.throwIfNot (lockedRev == input.rev) ''
              Cargo.lock pins ${p.name} at ${lockedRev}
              but its flake input is at ${input.rev}.
              Re-sync them with `nix flake update` and/or `cargo update`.
            ''
              (drv.overrideAttrs (_: { src = input; })));
      };

      # Common arguments can be set here to avoid repeating them later
      commonArgs = {
        inherit src cargoVendorDir;
        inherit (craneLib.crateNameFromCargoToml { inherit src; }) version;
        strictDeps = true;
        nativeBuildInputs = [
          self.pkg-config
        ];
      };

      # Build *just* the cargo dependencies, so we can reuse
      # all of that work (e.g. via cachix) when running in CI
      cargoArtifacts = craneLib.buildDepsOnly commonArgs;

      # The two programs that ship are optimized as wholes: on qemu's `qemu-img`
      # the driver then runs 2.6% fewer instructions, and a step's start is 2%
      # shorter. Set for them and not in Cargo.toml, where every test binary
      # would be linked that way too.
      shippedArgs = commonArgs // {
        CARGO_PROFILE_RELEASE_LTO = "fat";
        CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "1";
        # The tests run in the `nix-ninja-nextest` check and in CI's `cargo
        # test`; here they compiled the crate a second time in every build.
        doCheck = false;
      };
      shippedArtifacts = craneLib.buildDepsOnly shippedArgs;

      # What the linker is told for the two of them. Each starts for one step
      # or one compile, so a start is much of what it costs:
      #
      # - Static: loading shared libraries was a third of the processor time.
      #   The library is named to this one link and not as an input, or the
      #   tests would link against it too.
      # - At a fixed address: every table of addresses was corrected at each
      #   start, 12,000 of them on 60 pages, each page then copied.
      # - Without the start file's list of unwind tables, which it reads whole
      #   where the program is static and at a fixed address. A panic finds
      #   them through the program's headers. The start file calls the two
      #   functions only where they are there.
      #
      # The last two are a sixth of a start.
      linkedForStart = lib.concatStringsSep " " [
        "-C target-feature=+crt-static"
        "-L native=${self.glibc.static}/lib"
        "-C relocation-model=static"
        "-C link-arg=-Wl,--defsym=__register_frame_info=0"
        "-C link-arg=-Wl,--defsym=__deregister_frame_info=0"
      ];

      craneLibLLvmTools = craneLib.overrideToolchain
        (inputs.fenix.packages.${self.system}.complete.withComponents [
          "cargo"
          "llvm-tools"
          "rustc"
        ]);

    in {
      inherit craneLib;

      # Internal attr for code-reuse across flake modules.
      _nix-ninja = {
        inherit cargoArtifacts commonArgs src;
      };

      mkMesonPackage = self.callPackage ./pkgs/mkMesonPackage {
        inherit (self) nix-ninja nix-ninja-task;
        nix = inputs.nix.packages.${self.system}.nix;
      };
      mkCMakePackage = self.callPackage ./pkgs/mkCMakePackage {
        inherit (self) nix-ninja nix-ninja-task;
        nix = inputs.nix.packages.${self.system}.nix;
      };

      # meson --internal symbolextractor depends on readelf.
      # meson = super.meson.overrideAttrs(o: {
      #   buildInputs = (o.buildInputs or []) ++ [
      #     self.binutils
      #   ];
      # });

      nix-ninja-llvm-coverage = craneLibLLvmTools.cargoLlvmCov (commonArgs // {
        inherit cargoArtifacts;
      });

      # Build the actual crate itself, reusing the dependency
      # artifacts from above.
      nix-ninja = craneLib.buildPackage (shippedArgs // {
        cargoArtifacts = shippedArtifacts;
        pname = "nix-ninja";
        cargoExtraArgs = "-p nix-ninja";
        cargoBuildCommand = "cargoWithProfile rustc";
        cargoBuildExtraArgs = "--bin nix-ninja -- ${linkedForStart}";
      });

      nix-ninja-task = craneLib.buildPackage (shippedArgs // {
        cargoArtifacts = shippedArtifacts;
        pname = "nix-ninja-task";
        cargoExtraArgs = "-p nix-ninja-task";
        cargoBuildCommand = "cargoWithProfile rustc";
        cargoBuildExtraArgs = "--bin nix-ninja-task -- ${linkedForStart}";
        # Every task derivation refers to nix-ninja-task, so a change to its
        # store path rebuilds every task of every build: only the sources it
        # is built from belong here. It depends on no other workspace crate.
        # vendor-n2 is a named workspace member, and cargo refuses to load
        # the workspace without its manifest and the targets that manifest
        # declares (src/lib.rs, the two benches); its other sources stay out.
        src = lib.fileset.toSource {
          root = ../../.;
          fileset = inputs.globset.lib.globs ../../. [
            "Cargo.{toml,lock}"
            "crates/nix-ninja-task/Cargo.toml"
            "crates/nix-ninja-task/**/*.rs"
            "vendor-n2/Cargo.toml"
            "vendor-n2/src/lib.rs"
            "vendor-n2/benches/*.rs"
          ];
        };
      });

      example-hello = self.mkMesonPackage {
        name = "example-hello";
        src = ./examples/hello;
        target = "hello";
      };

      # UPSTREAM #16's subject. Same sources as example-hello, configured
      # through the cached configure derivation instead of `meson setup`
      # inside the ninja derivation, so the two are directly comparable and
      # the flag has a package behind it rather than an argument.
      example-hello-cached-configure = self.mkMesonPackage {
        name = "example-hello-cached-configure";
        src = ./examples/hello;
        target = "hello";
        useConfigureCache = true;
      };

      # The generated-header class: a header produced during the build and
      # declared order-only on the compile edge, so it does not exist when
      # the driver scans. libvmaf's vcs_version.h and liblapack's
      # VerifyFortran.h are this shape, and nix itself failed three separate
      # ways on it before it built.
      example-generated-header = self.mkMesonPackage {
        name = "example-generated-header";
        src = ./examples/generated-header;
        target = "main";
      };

      # The same header, which the graph does not tie to the compile that
      # reads it. Lix's build-remote.cc is this shape.
      example-undeclared-generated-header = self.mkMesonPackage {
        name = "example-undeclared-generated-header";
        src = ./examples/generated-header;
        target = "undeclared";
      };

      # The same header again, read by a source the build writes.
      example-undeclared-header-generated-source = self.mkMesonPackage {
        name = "example-undeclared-header-generated-source";
        src = ./examples/generated-header;
        target = "shipped";
      };

      example-header = self.mkMesonPackage {
        name = "example-header";
        src = ./examples/header;
        target = "hello";
        nativeBuildInputs = [ self.nlohmann_json ];
      };

      example-multi-source = self.mkMesonPackage {
        name = "example-multi-source";
        src = ./examples/multi-source;
        target = "main";
      };

      example-shared-lib = self.mkMesonPackage {
        name = "example-shared-lib";
        src = ./examples/shared-lib;
        target = "main";
      };

      # The same project installed by `meson install`: two shared libraries
      # and the executable linked against them.
      example-meson-install = self.mkMesonPackage {
        name = "example-meson-install";
        src = ./examples/shared-lib;
        install = true;
      };

      example-run-script = self.mkMesonPackage {
        name = "example-run-script";
        src = ./examples/run-script;
        target = "main";
      };

      example-dynamic-deps= self.mkMesonPackage {
        name = "example-dynamic-deps";
        src = ./examples/dynamic-deps;
        target = "main";
        nativeBuildInputs = [ self.nlohmann_json self.pkg-config ];
      };

      # A generated header reached through TWO order-only phony hops, which
      # is what CMake emits for `add_dependencies(<lib> <custom target>)`.
      # The meson example above cannot stand in for it: meson writes
      # RELATIVE include directories, so the scan's spelling and the graph's
      # agree there, while CMake writes absolute ones and they do not.
      #
      # It is a reduction of svt-av1's arrangement (a BYPRODUCTS stamp edge,
      # the consumer in a different directory from the generator, one of its
      # three translation units not including the header) and it does NOT
      # reproduce svt-av1's failure, which stands open. What it does cover
      # is the CMake route end to end under NIX_NINJA_DRV, which nothing in
      # this tree covered before.
      example-cmake-order-only-header = self.mkCMakePackage {
        name = "example-cmake-order-only-header";
        src = ./examples/cmake-order-only-header;
        target = "app";
      };

      example-cmake-hello = self.mkCMakePackage {
        name = "example-cmake-hello";
        src = ./examples/cmake-hello;
        target = "hello";
      };

      # example-hello-cached-configure's CMake twin: configuring runs in a
      # derivation of its own on the stub tree.
      example-cmake-hello-cached-configure = self.mkCMakePackage {
        name = "example-cmake-hello-cached-configure";
        src = ./examples/cmake-hello;
        target = "hello";
        useConfigureCache = true;
      };

      # A configure-time try_compile of a project with a target of its own
      # (not a cmTC_* probe), as FortranCInterface and others run.
      example-cmake-named-try-compile = self.mkCMakePackage {
        name = "example-cmake-named-try-compile";
        src = ./examples/cmake-named-try-compile;
        target = "hello";
      };

      # The same, configured in a derivation of its own, where nix-ninja has
      # no daemon to build a try_compile with. A project try_compile compiles
      # its sources from the tree, which the stub tree empties, so the tree is
      # kept whole.
      example-cmake-named-try-compile-cached-configure = self.mkCMakePackage {
        name = "example-cmake-named-try-compile-cached-configure";
        src = ./examples/cmake-named-try-compile;
        target = "hello";
        useConfigureCache = true;
        configureSourceFilter = src: src;
      };

      # `all` is phony, so its files are collected into one output.
      example-cmake-collect = self.mkCMakePackage {
        name = "example-cmake-collect";
        src = ./examples/cmake-hello;
        targets = [ "all" ];
      };

      # A versioned shared library with its aliases, an executable linked
      # against it, a header and a data file from the source tree, installed
      # by `cmake --install`.
      example-cmake-install = self.mkCMakePackage {
        name = "example-cmake-install";
        src = ./examples/cmake-install;
        install = true;
      };

      # Configure-time Fortran/C detection. FortranCInterface_VERIFY() runs
      # during configure, so this example fails at configure or not at all.
      # Its verify project is a try_compile with a target of its own
      # (VerifyFortranC) whose Fortran compile needs a dyndep file. Run by
      # nix-ninja under builder-rpc-v0 that build was refused
      # (`Operation 46 not allowed inside derivation`, the dyndep pre-build's
      # BuildPathsWithResults); ninja-dispatch.nix now hands every
      # configure-time build to real ninja, and the example builds. A VM
      # test (nix-build-fortran-c-interface) holds it.
      example-fortran-c-interface = self.mkCMakePackage {
        name = "example-fortran-c-interface";
        src = ./examples/fortran-c-interface;
        target = "app";
        nativeBuildInputs = [ self.gfortran ];
      };

      # The smallest build that cannot succeed without ninja dyndep: one
      # Fortran module defined in one file and used in another, so the
      # compile order is not knowable from the graph alone. No
      # configure-time detection, which is what separates it from
      # example-fortran-c-interface above and is why it is the one to
      # measure the blast radius with.
      #
      # IT FAILS TODAY, DELIBERATELY, with
      # `Operation 46 not allowed inside derivation`: under `builder-rpc-v0`
      # the driver's dyndep pre-build cannot realise the dyndep file. Two
      # files and one module are enough, which bounds the defect to the
      # dyndep pre-build itself and to the configuration these examples run
      # under. Its neighbor failed the same way only inside its
      # configure-time try_compile, which real ninja now runs.
      example-fortran-module = self.mkCMakePackage {
        name = "example-fortran-module";
        src = ./examples/fortran-module;
        target = "app";
        nativeBuildInputs = [ self.gfortran ];
      };

      mkRecursivePackage = self.callPackage ./pkgs/mkRecursivePackage {
        inherit (self) nix-ninja nix-ninja-task;
        nix = inputs.nix.packages.${self.system}.nix;
      };

      # The same two Fortran files as example-fortran-module, built on the
      # CONSUMER's configuration: plain recursive-nix, driver in local mode.
      # The pair is the point - one expression per configuration over one
      # source tree is the only way to tell a tool defect from a
      # configuration defect, and this tree had no way to tell them apart.
      example-fortran-module-recursive = self.mkRecursivePackage {
        name = "example-fortran-module-recursive";
        src = ./examples/fortran-module;
        target = "app";
        nativeBuildInputs = [ self.gfortran ];
        # RUN IT. A build that resolved no Fortran task would exit 0 and
        # install nothing this checks, and dyndep's whole job is the ORDER -
        # the module has to be compiled before its user, and the only
        # evidence of that surviving into the output is the program working.
        postInstall = ''
          $out/bin/app | grep -q "hello from a fortran module"
        '';
      };

      # liblapack's failing shape on the CONSUMER's configuration, which is
      # where it actually fails. The builder-rpc-v0 sibling above dies
      # earlier, at the dyndep pre-build, so it can say nothing about the
      # empty mangling section.
      example-fortran-c-interface-recursive = self.mkRecursivePackage {
        name = "example-fortran-c-interface-recursive";
        src = ./examples/fortran-c-interface;
        target = "app";
        nativeBuildInputs = [ self.gfortran ];
      };

      # openblas's shape, on the consumer's configuration.
      example-dotdot-source-include = self.mkRecursivePackage {
        name = "example-dotdot-source-include";
        src = ./examples/dotdot-source-include;
        target = "app";
        # What a caller passes has to reach configure: the builder once set
        # both attributes over the caller's.
        cmakeFlags = [ "-DNN_CALLER_FLAG=1" ];
        preConfigure = "nnCallerRan=1";
        postConfigure = ''
          [ "$nnCallerRan" = 1 ] && grep -q '^NN_CALLER_FLAG:' CMakeCache.txt
        '';
        postInstall = ''
          $out/bin/app | grep -q "generic impl reached through dotdot"
        '';
      };

      # SVT-AV1'S FAILING TRANSLATION UNIT, on the consumer's configuration.
      # Every earlier attempt at this class was built under builder-rpc-v0,
      # which is not the route the failure was reported from, and a
      # reduction on the wrong configuration is what this tree spent a day
      # learning to distrust. Local mode also removes the output-naming
      # problem that stopped an object being a target at all.
      example-svt-av1-enc-handle = self.mkRecursivePackage {
        name = "example-svt-av1-enc-handle";
        src = self.svt-av1.src;
        target = "Source/Lib/Globals/CMakeFiles/GLOBALS.dir/enc_handle.c.o";
        nativeBuildInputs = [ self.nasm ];
        install = "mkdir -p $out && cp Source/Lib/Globals/CMakeFiles/GLOBALS.dir/enc_handle.c.o $out/";
      };

      example-nix = self.callPackage ./examples/nix { src = inputs.nix-example-src; };
    };

  perSystem = { system, ... }: {
    _module.args.pkgs = import inputs.nixpkgs {
      inherit system;
      overlays = [ self.overlays.internal ];
    };
  };
}
