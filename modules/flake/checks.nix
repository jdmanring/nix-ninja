{ lib, inputs, ... }:
{
  perSystem = { pkgs, ... }:
    let
      inherit (pkgs) craneLib;
      inherit (pkgs._nix-ninja) cargoArtifacts commonArgs src;

    in {
      checks = {
        # Run clippy (and deny all warnings) on the crate source,
        # again, reusing the dependency artifacts from above.
        #
        # Note that this is done as a separate derivation so that
        # we can block the CI if there are issues here, but not
        # prevent downstream consumers from building our crate by itself.
        nix-ninja-clippy = craneLib.cargoClippy (commonArgs // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "--all-targets -- --deny warnings";
        });

        nix-ninja-doc = craneLib.cargoDoc (commonArgs // {
          inherit cargoArtifacts;
        });

        # mkMesonPackage and mkCMakePackage set preConfigure, cmakeFlags and
        # passthru for their own use. A caller's value for each must survive,
        # not be replaced in silence. Reading the attributes builds nothing; a
        # missing one is a failed case, not an evaluation error, so every case
        # reports.
        nix-ninja-helpers-keep-caller-args =
          let
            common = {
              name = "t";
              src = ./examples/hello;
              target = "t";
              preConfigure = "caller-pre";
              passthru.callerKey = "kept";
            };
            meson = pkgs.mkMesonPackage common;
            mesonCached = pkgs.mkMesonPackage (common // { useConfigureCache = true; });
            cmake = pkgs.mkCMakePackage (common // { cmakeFlags = [ "-DCALLER=1" ]; });
            # The nix the overlay hands both helpers.
            nixPkg = inputs.nix.packages.${pkgs.stdenv.hostPlatform.system}.nix;
            failures = lib.runTests {
              testMesonPreConfigure = {
                expr = lib.hasSuffix "caller-pre" meson.preConfigure;
                expected = true;
              };
              testMesonConfigureDrvPreConfigure = {
                expr = lib.hasSuffix "caller-pre" (mesonCached.configureDrv.preConfigure or "");
                expected = true;
              };
              testCMakePreConfigure = {
                expr = lib.hasSuffix "caller-pre" cmake.preConfigure;
                expected = true;
              };
              testCMakeFlagsKeepBoth = {
                expr = [ (builtins.head cmake.cmakeFlags) (lib.last cmake.cmakeFlags) ];
                expected = [ "-GNinja" "-DCALLER=1" ];
              };
              testMesonPassthru = {
                expr = [ (meson.callerKey or null) (meson ? target) ];
                expected = [ "kept" true ];
              };
              testCMakePassthru = {
                expr = [ (cmake.callerKey or null) (cmake ? target) ];
                expected = [ "kept" true ];
              };
              # nix reaches the package as a binary on PATH, never as a build
              # input whose dev output would propagate its libraries. Compared
              # as text: a regex may not carry a store-path reference.
              # Input membership is by drvPath: stdenv swaps nix for its -dev
              # output, which shares the derivation but not the store path.
              testNixOnPathNotAnInput = {
                expr = map (d: [
                  (lib.hasInfix (builtins.unsafeDiscardStringContext "export PATH=\"${lib.getBin nixPkg}/bin:$PATH\"")
                    (builtins.unsafeDiscardStringContext d.preConfigure))
                  (builtins.elem nixPkg.drvPath (map (i: i.drvPath or null) d.nativeBuildInputs))
                ]) [ meson cmake ];
                expected = [ [ true false ] [ true false ] ];
              };
              testFixupSkipped = {
                expr = map (d: d.dontFixup or false) [ meson cmake ];
                expected = [ true true ];
              };
              # Meson hands `NINJA` to the CMake it runs for a dependency
              # lookup, so both meson stages export the dispatcher, never the
              # bare driver: a try-compile under the driver submits the outer
              # output. Compared as text, as above.
              testMesonNinjaIsTheDispatcher = {
                expr = map (p: lib.hasInfix
                  (builtins.unsafeDiscardStringContext "export NINJA=\"${meson.dispatchNinja}\"")
                  (builtins.unsafeDiscardStringContext p)) [
                    meson.preConfigure
                    (mesonCached.configureDrv.preConfigure or "")
                  ];
                expected = [ true true ];
              };
              testPreferLocalBuild = {
                expr = map (d: d.preferLocalBuild or false) [ meson cmake ];
                expected = [ true true ];
              };
            };
          in
          pkgs.runCommand "nix-ninja-helpers-keep-caller-args" { } (
            if failures == [ ] then "touch $out"
            else "echo ${lib.escapeShellArg (builtins.toJSON failures)} >&2; exit 1"
          );

        # Check formatting
        nix-ninja-fmt = craneLib.cargoFmt {
          inherit src;
        };

        nix-ninja-toml-fmt = craneLib.taploFmt {
          src = lib.fileset.toSource {
            root = ../../.;
            fileset = inputs.globset.lib.globs ../../. [
              "**/*.toml"
            ];
          };

          # taplo arguments can be further customized below as needed
          # taploExtraArgs = "--config ./taplo.toml";
        };

        # The gates decide what lands, so a script defect there is a wrong
        # verdict: an unguarded cd tests another directory, an unread variable
        # is a control nobody scores. SC2006 (a backtick substitution) is a
        # style code, asked for by name: a backtick in quoted prose runs it.
        nix-ninja-shellcheck = pkgs.runCommand "nix-ninja-shellcheck" {
          nativeBuildInputs = [ pkgs.shellcheck ];
          src = lib.fileset.toSource {
            root = ../../.;
            fileset = lib.fileset.difference
              (inputs.globset.lib.globs ../../. [ "**/*.sh" ])
              ../../vendor-n2;
          };
        } ''
          cd "$src"
          find . -name '*.sh' > "$TMPDIR/scripts"
          [ "$(wc -l < "$TMPDIR/scripts")" -gt 0 ] || { echo "no scripts found" >&2; exit 1; }
          xargs shellcheck -x -S warning < "$TMPDIR/scripts"
          xargs shellcheck -x -i SC2006 < "$TMPDIR/scripts"
          touch "$out"
        '';

        # Check the lockfile against the pinned advisory database. Crane
        # ignores yanked status; the sandbox has no crates.io index.
        nix-ninja-audit = craneLib.cargoAudit {
          inherit src;
          inherit (inputs) advisory-db;
        };

        # Audit licenses
        nix-ninja-deny = craneLib.cargoDeny {
          src = lib.fileset.toSource {
            root = ../../.;
            fileset = inputs.globset.lib.globs ../../. [
              "deny.toml"
              "Cargo.lock"
              "**/Cargo.toml"
              "**/*.rs"
            ];
          };
        };

        # Run tests with cargo-nextest. The `nix-ninja` package does not run
        # its own. Every test runs, though one fails: some fail only here, and
        # each would otherwise hide the next.
        nix-ninja-nextest = craneLib.cargoNextest (commonArgs // {
          inherit cargoArtifacts;
          cargoNextestExtraArgs = "--no-fail-fast";
          partitions = 1;
          partitionType = "count";
          cargoNextestPartitionsExtraArgs = "--no-tests=pass";
        });

        # deps-infer's libclang scanner sits behind the `clang` feature, which
        # no other check enables. clang-sys loads libclang at run time, so the
        # tests that parse a file need it named.
        nix-ninja-clang = craneLib.cargoNextest (commonArgs // {
          inherit cargoArtifacts;
          pname = "nix-ninja-clang";
          cargoExtraArgs = "-p deps-infer --features clang";
          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          partitions = 1;
          partitionType = "count";
          cargoNextestPartitionsExtraArgs = "--no-tests=pass";
        });
      };
    };
}
