{
  description = "Ninja compatible incremental C/C++ build system with Nix";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    # Nix 2.37 builds boost 1.93's b2 through `boost-build`, and the stable
    # nixpkgs applies `fix-clang-target.patch` to it with no upper version
    # bound, so the patch fails and nix never builds. This revision carries
    # the upstream `versionOlder "1.88"` guard, and nix built against it is
    # on cache.nixos.org. Move it only together with `nix`, after checking
    # that the pair still substitutes.
    nixpkgs-for-nix.url = "github:NixOS/nixpkgs/ff8c1669a92f2e940794464130164ea73ed8c9a6";
    # The source example-nix builds per translation unit with this flake's
    # own nixpkgs, held at a 2.36-era revision: nix 2.37 needs boost 1.93,
    # which nix master builds from a beta in its own
    # `packaging/dependencies.nix` because no nixpkgs carries it, and this
    # nixpkgs has 1.91. DEFER(a nixpkgs this flake follows carries boost
    # 1.93): move it to the `nix` input's revision.
    nix-example-src = {
      url = "github:NixOS/nix/4d4c7633ab23d614eda0cdca8d6196f0fcb8f565";
      flake = false;
    };
    nix = {
      url = "github:NixOS/nix/2984107c252701cd23103cdc6b8ac2b229ebe7a9";
      inputs.nixpkgs.follows = "nixpkgs-for-nix";
      inputs.nixpkgs-23-11.follows = "";
      inputs.nixpkgs-regression.follows = "";
    };
    globset = {
      url = "github:pdtpartners/globset";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
    fenix = {
      url = "github:nix-community/fenix";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.rust-analyzer-src.follows = "";
    };
    advisory-db = {
      url = "github:rustsec/advisory-db";
      flake = false;
    };
    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };
    flake-compat = {
      url = "github:edolstra/flake-compat";
      flake = false;
    };

    # The Cargo git dependencies, as locked inputs so their narHashes are
    # recorded. That lets evaluation resolve them from the Nix store without
    # network access (Cargo.lock alone records only the rev, which is not
    # enough) — needed by the offline NixOS test VMs, which cache all flake
    # inputs. Keep their revs in sync with Cargo.lock; the vendoring override
    # in `modules/flake/overlays.nix` checks this.
    harmonia = {
      url = "github:nix-community/harmonia";
      flake = false;
    };
    n2 = {
      url = "github:hinshun/n2?ref=feature/minimal-pub";
      flake = false;
    };
  };

  outputs = inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [ "x86_64-linux" "aarch64-linux" ];
      imports = [ ./modules ];
      flake = { inherit (inputs.nixpkgs) lib; };
    };
}
