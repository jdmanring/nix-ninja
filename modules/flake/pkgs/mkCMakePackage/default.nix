# mkMesonPackage's CMake sibling (upstream #20). The differences are the
# configure tool and two flags: `-GNinja` so CMake emits a ninja graph, and
# `CMAKE_MAKE_PROGRAM` pointed at the ninja dispatcher (`dispatchNinja`,
# ninja-dispatch.nix), which hands the `--version` probe and the `-t` tools
# to nix-ninja and every configure-time build to real ninja. Everything
# else - the unset-$out hack, the text-CA outer derivation, the
# `builtins.outputOf` target handle - is the meson builder's, kept in the
# same shape so a fix in one is findable from the other.
{ lib
, callPackage
, cmake
, coreutils
, findutils
, ninja
, nix
, nix-ninja
, nix-ninja-task
, patchelf
, srcOnly
, stdenv
}:

{ name ? "${args'.pname}-${args'.version}"
, src
  # One ninja target that produces one file; `passthru.target` is the
  # directory holding that file at its build path.
, target ? null
  # Several targets, phony ones included (`all`): their files are collected
  # into `passthru.target`, each at its build path.
, targets ? null
  # Build `all` and run `cmake --install` into `passthru.target`.
, install ? false
, nativeBuildInputs ? [ ]
, ...
}@args':

assert lib.assertMsg ((if install then 1 else 0) + (if target != null then 1 else 0)
  + (if targets != null then 1 else 0) == 1)
  "mkCMakePackage: set exactly one of `target`, `targets` and `install`";

let
  # The final derivation's output that holds the result.
  outputName =
    if target != null then builtins.replaceStrings ["/"] ["-"] target else "out";
  buildTargets = if install then [ "all" ] else targets;

  dispatchNinja = callPackage ../ninja-dispatch.nix { inherit ninja nix-ninja; };

  configureSrcLib = callPackage ../configure-src.nix { inherit coreutils findutils; };

  # `targets`, `install` and the cache options stay out of the derivation's
  # environment; `target` stays in, where it has always been, so a
  # single-target package's derivation is unchanged.
  baseArgs = builtins.removeAttrs args' [
    "targets" "install" "useConfigureCache" "configureSourceFilter"
  ];

  # The caller's flags follow ours rather than being replaced by them; a
  # later -D wins in CMake, and a second -G is CMake's own error. Shared by
  # the configure derivation, which must configure exactly as this one would.
  allCmakeFlags = [
    "-GNinja"
    "-DCMAKE_MAKE_PROGRAM=${dispatchNinja}"
  ] ++ lib.optionals install [
    # The setup hook passes install directories below the outer `$out`,
    # which is not where `cmake --install --prefix` writes; relative ones
    # follow the prefix.
    "-DCMAKE_INSTALL_BINDIR=bin"
    "-DCMAKE_INSTALL_SBINDIR=sbin"
    "-DCMAKE_INSTALL_INCLUDEDIR=include"
    "-DCMAKE_INSTALL_LIBDIR=lib"
    "-DCMAKE_INSTALL_LIBEXECDIR=libexec"
    "-DCMAKE_INSTALL_DATAROOTDIR=share"
    "-DCMAKE_INSTALL_MANDIR=share/man"
    "-DCMAKE_INSTALL_INFODIR=share/info"
    "-DCMAKE_INSTALL_DOCDIR=share/doc/${name}"
    "-DCMAKE_INSTALL_LOCALEDIR=share/locale"
    # A task rewrites each built file's RPATH to the store paths of the
    # libraries it links, so the build-tree RPATH `cmake --install` would
    # replace is gone; link with the install RPATH from the start.
    "-DCMAKE_BUILD_WITH_INSTALL_RPATH=ON"
    "-DCMAKE_INSTALL_RPATH=\$ORIGIN/../lib"
  ] ++ args'.cmakeFlags or [ ];

  # UPSTREAM #16 FOR CMAKE, mkMesonPackage's `useConfigureCache`: configure
  # in a derivation of its own, on a tree that keeps every source NAME and
  # stubs the contents of everything but build-system files
  # (configure-src.nix), so a source edit leaves configuring cached. Opt-in;
  # passing nothing leaves the derivation unchanged.
  useConfigureCache = args'.useConfigureCache or false;
  configureSrc =
    if args' ? configureSourceFilter then
      args'.configureSourceFilter src
    else
      configureSrcLib.stub { inherit name src; };

  # CMake writes ABSOLUTE paths through the source and build directories
  # into every file it generates, so the configured tree is reusable only at
  # the same paths: the source root must unpack under the same name in both
  # derivations, which a package choosing its own source root breaks.
  cacheBlockers =
    (lib.optional (args' ? configurePhase)
      "sets its own configurePhase, which the cached path replaces")
    ++ (lib.optional (args' ? dontUseCmakeConfigure)
      "sets dontUseCmakeConfigure, so the configure derivation would produce no build directory")
    ++ (lib.optional (args' ? dontUseCmakeBuildDir)
      "builds inside the source tree, so its reads cannot be told from its build directory")
    ++ (lib.optional (args' ? cmakeBuildDir && (lib.hasPrefix "/" (toString args'.cmakeBuildDir)
        || lib.elem ".." (lib.splitString "/" (toString args'.cmakeBuildDir))))
      "sets a cmakeBuildDir outside the source tree the derivations share")
    ++ (lib.optional (args' ? sourceRoot || args' ? setSourceRoot)
      "chooses its own source root, which the configure tree's recorded name would not match");

  # An ORDINARY derivation, cacheable and substitutable, as in mkMesonPackage.
  configureDrv = assert lib.assertMsg (cacheBlockers == [ ])
    "mkCMakePackage: useConfigureCache cannot be used with a package that ${lib.head cacheBlockers}";
    stdenv.mkDerivation (baseArgs // {
    name = "${name}-configure";
    src = configureSrc;
    postUnpack = lib.optionalString (!(args' ? configureSourceFilter))
      configureSrcLib.restoreSourceRoot + args'.postUnpack or "";
    # THE SETUP HOOK MUST COMPUTE THE FLAGS IT WOULD IN THE NINJA
    # DERIVATION, where `out = "/nonexistent"`: the prefix, every install
    # directory it derives from an output (`''${!outputBin}/bin`, ...) and the
    # doc directory's fallback name, which it takes from `$name`. Here the
    # real `$out` and this derivation's name would be written into every
    # generated file, and a compile flag built from them would name a path
    # the per-TU derivations do not carry. Set before the hook reads them.
    prefix = "/nonexistent";
    preConfigure = ''
      nnOut=/nonexistent
      outputBin=nnOut outputInclude=nnOut outputMan=nnOut outputInfo=nnOut
      outputDoc=nnOut outputLib=nnOut
      name=${lib.escapeShellArg "${name}.drv"}
    '' + args'.preConfigure or "";
    nativeBuildInputs = [ cmake coreutils ninja ] ++ nativeBuildInputs;
    cmakeFlags = allCmakeFlags;
    dontUseNinjaBuild = true;
    dontUseNinjaInstall = true;
    dontUseNinjaCheck = true;
    buildPhase = ''
      runHook preBuild
      runHook postBuild
    '';
    # The configured build directory, and beside it `.nn-configure-reads`:
    # a checksum of every source file CMake read, as this tree had it. CMake
    # lists them as the implicit inputs of the edge that regenerates
    # build.ninja (`RERUN_CMAKE`); its own modules and the build directory
    # are left out.
    installPhase = ''
      runHook preInstall
      bd="$PWD"
      # Where the unpack put the source, not a guess from the build
      # directory, which may be nested (`cmakeBuildDir = "build/x"`).
      src_root="$NIX_BUILD_TOP/$sourceRoot"
      cp -r "$bd" "$out"
      awk '
        /^build build\.ninja[ :]/ {
          line = $0
          while (line ~ /\$$/ && (getline more) > 0) { sub(/\$$/, "", line); line = line more }
          n = split(line, parts, / \| /)
          if (n < 2) exit
          sub(/ \|\|.*/, "", parts[2])
          gsub(/\$ /, "\001", parts[2])
          m = split(parts[2], files, " ")
          for (i = 1; i <= m; i++) { f = files[i]; gsub(/\001/, " ", f); print f }
          exit
        }' build.ninja \
        | while IFS= read -r f; do
            case "$f" in
              "$bd"/*) ;;
              "$src_root"/*) printf '%s\n' "''${f#"$src_root"/}" ;;
            esac
          done > "$NIX_BUILD_TOP/.nn-reads"
      # Every configure reads at least the top CMakeLists.txt; an empty list
      # means the edge was not found or parsed, and an empty check passes.
      if ! grep -qx 'CMakeLists.txt' "$NIX_BUILD_TOP/.nn-reads"; then
        echo "mkCMakePackage: no RERUN_CMAKE read list naming CMakeLists.txt in build.ninja; refusing to cache a configuration nothing checks" >&2
        exit 1
      fi
      (cd "$src_root" && xargs -d '\n' -r sha256sum -- < "$NIX_BUILD_TOP/.nn-reads") \
        > "$out/.nn-configure-reads"
      runHook postInstall
    '';
    doCheck = false;
    doInstallCheck = false;
    dontFixup = true;
  });

  ninjaDrv = stdenv.mkDerivation (baseArgs // {
    name = "${name}.drv";

    # See mkMesonPackage: stdenv's genericBuild assumes `out` is set, and
    # builder-rpc-v0 intentionally leaves it unset.
    out = "/nonexistent";

    # The unpacked, patched tree the dynamic tasks scan (see mkMesonPackage).
    NIX_NINJA_SCAN_SRC = srcOnly (baseArgs // { inherit name; });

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

    # CMake's configure-time builds (every try_compile) must run under real
    # ninja: nix-ninja in NIX_NINJA_DRV mode submits the outer output, and a
    # second submission from a probe is refused as a duplicate.
    # `dispatchNinja` (../ninja-dispatch.nix) holds the rule.
    # The caller's flags follow ours rather than being replaced by them; a
    # later -D wins in CMake, and a second -G is CMake's own error.
    cmakeFlags = allCmakeFlags;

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

  } // lib.optionalAttrs useConfigureCache {
    # Replace configuring with the cached tree, at the same paths (see
    # `cacheBlockers`). Writable because the build writes into it. The cache
    # holds only if every file CMake read had the same contents in the stub
    # tree as in this source.
    configurePhase = ''
      runHook preConfigure
      bd="''${cmakeBuildDir:-build}"
      mkdir -p "$(dirname "$bd")"
      cp -r "${configureDrv}" "$bd"
      chmod -R u+w "$bd"
      if ! sha256sum --check --quiet --strict < "$bd/.nn-configure-reads"; then
        echo "mkCMakePackage: CMake read the files above from the configure tree, where their contents differ from the source, so the cached configuration is stale; keep them with configureSourceFilter" >&2
        exit 1
      fi
      rm "$bd/.nn-configure-reads"
      cd "$bd"
      runHook postConfigure
    '';
  } // {
    buildPhase = ''
      runHook preBuild
      nix-ninja ${if target != null then target else lib.escapeShellArgs buildTargets}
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
      target = builtins.outputOf ninjaDrv.outPath outputName;
      # THE DISPATCH SCRIPT IS AN INPUT NOTHING ENUMERATES. It reaches the
      # derivation as a store path inside `cmakeFlags`, so it is a real input
      # but appears in none of the *BuildInputs lists - and the NixOS test
      # harness caches closures by walking exactly those lists. Without this
      # the test VM has to BUILD the script, which needs stdenv, which needs
      # a python it cannot download. Exposed rather than moved into
      # nativeBuildInputs because passthru is not part of the derivation and
      # moving it would re-key every package.
      inherit dispatchNinja;
    } // lib.optionalAttrs useConfigureCache {
      inherit configureDrv;
    };
  } // lib.optionalAttrs install {
    # Read by the driver, which runs it in the derivation that collects the
    # build, where `$out` is that derivation's output.
    NIX_NINJA_INSTALL = ''${cmake}/bin/cmake --install . --prefix "$out"'';
  } // lib.optionalAttrs (targets != null) {
    NIX_NINJA_COLLECT = "true";
  });

in ninjaDrv
