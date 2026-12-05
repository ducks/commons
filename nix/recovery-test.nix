let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
  node = { config, ... }: {
    imports = [ ./modules/collaboration.nix ];
    services.commons.collaboration.enable = true;
    users.users.alice = { isNormalUser = true; uid = 1100; extraGroups = [ "commons-members" ]; };
    users.users.bob = { isNormalUser = true; uid = 1101; extraGroups = [ "commons-members" ]; };
    environment.systemPackages = [ pkgs.util-linux pkgs.python3 config.services.postgresql.package ];
    environment.etc."commons-recovery/scripts/backup-collaboration" = { source = ../scripts/backup-collaboration; mode = "0755"; };
    environment.etc."commons-recovery/scripts/restore-collaboration" = { source = ../scripts/restore-collaboration; mode = "0755"; };
    environment.etc."commons-recovery/operations/quarantine-restore.sql".source = ../operations/quarantine-restore.sql;
    virtualisation.memorySize = 1024;
    system.stateVersion = "26.05";
  };
in pkgs.testers.runNixOSTest {
  name = "commons-recovery";
  nodes = {
    source = node;
    restored = { lib, ... }: {
      imports = [ node ];
      users.users.alice.uid = lib.mkForce 2100;
      users.users.reused = { isNormalUser = true; uid = 1100; extraGroups = [ "commons-members" ]; };
    };
    incompatible = node;
  };
  testScript = builtins.readFile ../tests/recovery.py;
}
