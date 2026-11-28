{ config, lib, pkgs, ... }:
let cfg = config.programs.commons.desktop;
in {
  options.programs.commons.desktop = {
    enable = lib.mkEnableOption "Commons collaboration desktop";
    package = lib.mkOption { type = lib.types.package; default = import ../desktop-package.nix { inherit pkgs; }; };
  };
  config = lib.mkIf cfg.enable { environment.systemPackages = [ cfg.package ]; };
}
