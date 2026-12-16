# mkMesonPackage's CMake sibling (upstream #20). The differences are the
# configure tool and two flags: `-GNinja` so CMake emits a ninja graph, and
# `CMAKE_MAKE_PROGRAM` pointed at nix-ninja, which answers the `--version`
# probe CMake runs at configure time (ninja CLI compatibility). Everything
# else - the unset-$out hack, the text-CA outer derivation, the
# `builtins.outputOf` target handle - is the meson builder's, kept in the
# same shape so a fix in one is findable from the other.
{ lib
, cmake
, coreutils
, ninja
, writeShellScript
, nix
, nix-ninja
, nix-ninja-task
, patchelf
, stdenv
}:

{ name ? "${args'.pname}-${args'.version}"
, src
, target
, nativeBuildInputs ? [ ]
, ...
}@args':

let
  normalizedTarget = builtins.replaceStrings ["/"] ["-"] target;

  dispatchNinja = writeShellScript "nn-cmake-dispatch" ''
    for a in "$@"; do
      case "$a" in
        cmTC_*) exec ${ninja}/bin/ninja "$@" ;;
      esac
    done
    exec ${nix-ninja}/bin/nix-ninja "$@"
  '';

  ninjaDrv = stdenv.mkDerivation (args' // {
    name = "${name}.drv";

    # See mkMesonPackage: stdenv's genericBuild assumes `out` is set, and
    # builder-rpc-v0 intentionally leaves it unset.
    out = "/nonexistent";

    nativeBuildInputs = [
      cmake
      coreutils
      ninja
      nix-ninja
      nix-ninja-task
      patchelf
    ] ++ nativeBuildInputs;

    requiredSystemFeatures = [ "builder-rpc-v0" ];

    # Configuring and writing the build graph mostly add files and
    # derivations to the store, which a remote builder would send back.
    preferLocalBuild = true;

    # CMake's configure-time try-compiles (cmTC_* targets) must run under
    # real ninja: nix-ninja in NIX_NINJA_DRV mode submits the outer output,
    # and a second submission from a probe is refused as a duplicate. Same
    # dispatch policy as a compiler drop-in shim: probe targets to ninja,
    # everything else to nix-ninja.
    # The caller's flags follow ours rather than being replaced by them; a
    # later -D wins in CMake, and a second -G is CMake's own error.
    cmakeFlags = [
      "-GNinja"
      "-DCMAKE_MAKE_PROGRAM=${dispatchNinja}"
    ] ++ args'.cmakeFlags or [ ];

    # Real ninja is present only for the try-compile dispatch; keep its
    # nixpkgs setup hook from taking over the phases.
    dontUseNinjaBuild = true;
    dontUseNinjaInstall = true;
    dontUseNinjaCheck = true;

    # Ours first, then the caller's, as in mkMesonPackage.
    preConfigure = ''
      # Only the binary: as a build input, nix's dev output propagates its
      # libraries' dev outputs and their dependencies (boost) into the
      # package's own search paths, where a package with its own boost found
      # two. The driver needs only `nix` on PATH, which resolves to the same
      # store path either way.
      export PATH="${lib.getBin nix}/bin:$PATH"
      export NIX_NINJA_DRV="true"
      export NINJA="${nix-ninja}/bin/nix-ninja"
      export NIX_CONFIG="extra-experimental-features = nix-command ca-derivations dynamic-derivations"
    '' + args'.preConfigure or "";

    buildPhase = ''
      runHook preBuild
      nix-ninja ${target}
      runHook postBuild
    '';

    # stdenv adds a -rpath with a self reference but self references are not
    # allowed by text output.
    NIX_NO_SELF_RPATH = true;

    # The driver submits the output itself and `$out` only stands in for
    # stdenv, so fixup has nothing to do and fails where it writes there
    # (a package's propagated inputs to `$out/nix-support`).
    dontFixup = true;

    __contentAddressed = true;
    outputHashMode = "text";
    outputHashAlgo = "sha256";

    passthru = (args'.passthru or { }) // {
      target = builtins.outputOf ninjaDrv.outPath normalizedTarget;
      # THE DISPATCH SCRIPT IS AN INPUT NOTHING ENUMERATES. It reaches the
      # derivation as a store path inside `cmakeFlags`, so it is a real input
      # but appears in none of the *BuildInputs lists - and the NixOS test
      # harness caches closures by walking exactly those lists. Without this
      # the test VM has to BUILD the script, which needs stdenv, which needs
      # a python it cannot download. Exposed rather than moved into
      # nativeBuildInputs because passthru is not part of the derivation and
      # moving it would re-key every package.
      inherit dispatchNinja;
    };
  });

in ninjaDrv
