# The source tree a cached configure runs on, shared by mkMesonPackage and
# mkCMakePackage (`useConfigureCache`).
#
# Dropping files by NAME is unsound: a build file enumerates its sources, and
# configuring fails on the missing file (`ERROR: File main.cpp does not
# exist` on the first attempt at this). So the tree keeps every NAME and
# stubs the contents: build-system files verbatim, everything else an empty
# file carrying the original's mode. Existence checks, globs and source lists
# all pass; a content edit to a stubbed file changes nothing in this tree.
#
# The tree is its own CONTENT-ADDRESSED derivation, which is what makes the
# edit free: the output path hashes outputs, so a stubbed edit rebuilds this
# cheap file walk and leaves the configure derivation untouched. An
# input-addressed copy would re-key on every edit and buy nothing.
#
# Configuring READS some sources: a version taken from a file's contents, a
# configure_file over a source, a script it executes. Read from this tree
# such a file is empty, and the cached configuration silently carries the
# empty value. So each builder records a checksum of every file its
# configure tool lists as read, and the build derivation checks them against
# the real source. It can also COMPILE sources from the tree, in a CMake
# project try_compile (`try_compile(... PROJECT ... SOURCE_DIR ...)`), which
# no read list names: a package that does needs `configureSourceFilter` to
# keep those sources.
#
# THE SOURCE ROOT KEEPS ITS NAME. Unpacked as is, this tree would land in a
# directory named after this derivation, while the build derivation unpacks
# `src` under its own name; CMake writes absolute paths through the source
# root into every generated file, and `meson install` reads them from its
# install plan. So the tree records the name `src` unpacks to, and
# `restoreSourceRoot`, run as `postUnpack`, moves the unpacked tree there.
{ stdenv, coreutils, findutils }:

{
  stub = { name, src }:
    stdenv.mkDerivation {
      name = "${name}-configure-src";
      inherit src;
      __contentAddressed = true;
      nativeBuildInputs = [ coreutils findutils ];
      phases = [ "unpackPhase" "patchPhase" "installPhase" ];
      installPhase = ''
        runHook preInstall
        mkdir -p "$out"
        cd "$NIX_BUILD_TOP/$sourceRoot"
        find . -mindepth 1 -print0 | while IFS= read -r -d "" entry; do
          rel="''${entry#./}"
          if [ -L "$entry" ]; then
            mkdir -p "$out/$(dirname "$rel")"
            cp -P "$entry" "$out/$rel"
          elif [ -d "$entry" ]; then
            mkdir -p "$out/$rel"
          else
            mkdir -p "$out/$(dirname "$rel")"
            case "$(basename "$entry")" in
              meson.build|meson_options.txt|CMakeLists.txt|configure.ac|Makefile.am|*.cmake|*.in)
                cp "$entry" "$out/$rel" ;;
              *)
                touch -d "@1" "$out/$rel"
                chmod --reference="$entry" "$out/$rel" ;;
            esac
          fi
        done
        basename "$sourceRoot" > "$out/.nn-source-root"
        runHook postInstall
      '';
    };

  restoreSourceRoot = ''
    nnSourceRoot="$(cat "$sourceRoot/.nn-source-root")"
    rm "$sourceRoot/.nn-source-root"
    if [ "$sourceRoot" != "$nnSourceRoot" ]; then
      mv "$sourceRoot" "$nnSourceRoot"
      sourceRoot="$nnSourceRoot"
    fi
  '';
}
