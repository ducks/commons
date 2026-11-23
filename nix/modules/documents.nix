{ config, lib, pkgs, ... }:
let
  cfg = config.services.commons.documents;
  integration = pkgs.writeTextDir "share/dbus-1/system-services/org.commons.Documents.service" ''
    [D-BUS Service]
    Name=org.commons.Documents
    Exec=${cfg.package}/bin/commons-documents --state-directory /var/lib/commons-documents
    User=commons-documents
    SystemdService=commons-documents.service
  '';
  policy = pkgs.writeTextDir "share/dbus-1/system.d/org.commons.Documents.conf" ''
    <!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN"
      "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
    <busconfig>
      <policy context="default">
        <deny own="org.commons.Documents"/>
        <deny send_destination="org.commons.Documents"/>
      </policy>
      <policy group="commons-documents">
        <allow send_destination="org.commons.Documents"/>
      </policy>
      <policy user="commons-documents">
        <allow own="org.commons.Documents"/>
      </policy>
      <policy user="root">
        <allow send_destination="org.commons.Documents"/>
      </policy>
    </busconfig>
  '';
in {
  options.services.commons.documents = {
    enable = lib.mkEnableOption "Commons Documents";
    package = lib.mkOption {
      type = lib.types.package;
      default = import ../package.nix { inherit pkgs; };
      description = "Package containing the Documents service and CLI.";
    };
  };
  config = lib.mkIf cfg.enable {
    users.groups.commons-documents = {};
    users.users.commons-documents = {
      isSystemUser = true;
      group = "commons-documents";
    };
    services.dbus.enable = true;
    services.dbus.packages = [ integration policy ];
    environment.systemPackages = [ cfg.package ];
    systemd.services.commons-documents = {
      description = "Commons Documents";
      serviceConfig = {
        Type = "dbus";
        BusName = "org.commons.Documents";
        ExecStart = "${cfg.package}/bin/commons-documents --state-directory /var/lib/commons-documents";
        User = "commons-documents";
        Group = "commons-documents";
        StateDirectory = "commons-documents";
        StateDirectoryMode = "0700";
        UMask = "0077";
        Restart = "on-failure";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
      };
    };
  };
}
