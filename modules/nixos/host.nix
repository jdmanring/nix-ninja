# What a NixOS host needs before it can build a package through nix-ninja: a
# Nix that speaks `builder-rpc-v0`, and a daemon whose own configuration has the
# experimental features and system features on. A client's command line cannot
# supply either, and the error blames the client.
{ nixInput }:

{ config, lib, pkgs, ... }:
let
  cfg = config.nix-ninja;
  features = [ "nix-command" "flakes" "dynamic-derivations" "ca-derivations" "recursive-nix" ];
in {
  options.nix-ninja.enable = lib.mkEnableOption "building packages through nix-ninja on this host";

  config = lib.mkIf cfg.enable {
    # The revision this flake pins and tests. A host may name another; the
    # assertion below only refuses one that is too old to have the protocol.
    nix.package = lib.mkDefault nixInput.packages.${pkgs.stdenv.hostPlatform.system}.nix;

    nix.settings = {
      experimental-features = features;
      extra-system-features = [ "builder-rpc-v0" "recursive-nix" ];
      # How long Nix sleeps when it finds an output locked. It locks each step
      # twice, and a builder forked in between keeps the first lock for a
      # moment, so with many short steps the default of 5 s is met often.
      build-poll-interval = lib.mkDefault 1;
    };

    assertions = [
      {
        assertion = config.nix.enable;
        message = "nix-ninja.enable needs this host's Nix daemon: set nix.enable.";
      }
      {
        assertion = lib.versionAtLeast config.nix.package.version "2.36";
        message = "nix-ninja needs a Nix with the builder-rpc-v0 protocol; nix.package is ${config.nix.package.version}. Leave nix.package unset to take the tested one.";
      }
    ];
  };
}
