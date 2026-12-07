{ config, lib, pkgs, ... }:
let
  cfg = config.services.commons.collaboration;
  integration = pkgs.writeTextDir "share/dbus-1/system-services/org.commons.Collaboration.service" ''
    [D-BUS Service]
    Name=org.commons.Collaboration
    Exec=${cfg.package}/bin/commons-collaboration
    User=commons-collaboration
    SystemdService=commons-collaboration.service
  '';
  policy = pkgs.writeTextDir "share/dbus-1/system.d/org.commons.Collaboration.conf" ''
    <!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN"
      "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
    <busconfig>
      <policy context="default">
        <deny own="org.commons.Collaboration"/>
        <deny send_destination="org.commons.Collaboration"/>
      </policy>
      <policy group="commons-members">
        <allow send_destination="org.commons.Collaboration"/>
      </policy>
      <policy user="commons-collaboration">
        <allow own="org.commons.Collaboration"/>
      </policy>
      <policy user="root">
        <allow send_destination="org.commons.Collaboration"/>
      </policy>
    </busconfig>
  '';
in {
  options.services.commons.collaboration = {
    enable = lib.mkEnableOption "Commons Collaboration";
    maxPageSize = lib.mkOption {
      type = lib.types.ints.between 1 1000;
      default = 100;
      description = "Maximum number of visible entries in a conversation or space page.";
    };
    maxMessageBytes = lib.mkOption {
      type = lib.types.ints.between 1 1048576;
      default = 65536;
      description = "Maximum UTF-8 source text bytes per message.";
    };
    maxEventBatch = lib.mkOption {
      type = lib.types.ints.between 1 1000;
      default = 100;
      description = "Maximum journal entries examined per catch-up request.";
    };
    retainedEvents = lib.mkOption {
      type = lib.types.ints.between 1 1000000;
      default = 10000;
      description = "Maximum retained change references per principal.";
    };
    wakeupIntervalSeconds = lib.mkOption {
      type = lib.types.ints.between 0 3600;
      default = 5;
      description = "Activity-independent empty wakeup interval; zero disables signals.";
    };
    maxMentions = lib.mkOption {
      type = lib.types.ints.between 0 100; default = 20;
      description = "Explicit mention recipients per chat send; zero disables mentions.";
    };
    maxSummaryCount = lib.mkOption {
      type = lib.types.ints.between 1 1000000; default = 1000;
      description = "Unread/mention summary count cap; responses indicate saturation.";
    };
    maxActivityEntries = lib.mkOption {
      type = lib.types.ints.between 1 100000; default = 10000;
      description = "Global maximum device/channel activity leases; local sessions share one lease per UID.";
    };
    presenceTtlSeconds = lib.mkOption {
      type = lib.types.ints.between 1 3600; default = 60;
      description = "Presence lease lifetime after a heartbeat.";
    };
    typingTtlSeconds = lib.mkOption {
      type = lib.types.ints.between 1 60; default = 5;
      description = "Typing lease lifetime, no greater than presence TTL.";
    };
    activityEnabled = lib.mkOption {
      type = lib.types.bool; default = true;
      description = "Enable ephemeral channel presence and typing independently of durable chat.";
    };
    inviteTtlSeconds = lib.mkOption {
      type = lib.types.ints.between 1 2592000; default = 86400;
      description = "Invitation lifetime; consumed/revoked records are retained until expiry for recovery.";
    };
    sessionTtlSeconds = lib.mkOption {
      type = lib.types.ints.between 1 31536000; default = 2592000;
      description = "Absolute device session lifetime, without sliding renewal.";
    };
    maxInvites = lib.mkOption {
      type = lib.types.ints.between 1 100000; default = 1000;
      description = "Maximum unexpired invitation records, including consumed and revoked invitations.";
    };
    maxSessionsPerPrincipal = lib.mkOption {
      type = lib.types.ints.between 1 1000; default = 10;
      description = "Maximum active sessions for each remote principal.";
    };
    maxInviteGrants = lib.mkOption {
      type = lib.types.ints.between 0 1000; default = 20;
      description = "Maximum explicit scope grants on a new-member invitation.";
    };
    network = {
      enable = lib.mkEnableOption "the Commons HTTPS API through nginx";
      hostName = lib.mkOption { type = lib.types.str; default = ""; description = "TLS hostname of this community node."; };
      enableACME = lib.mkEnableOption "NixOS-managed ACME certificates using HTTP-01 on port 80; configure security.acme terms and contact separately";
      certificateFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Runtime PEM certificate path; managed outside the Nix store."; };
      keyFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; description = "Runtime private-key path; never embed private keys in Nix expressions."; };
      port = lib.mkOption { type = lib.types.port; default = 4891; description = "Loopback HTTP upstream port; only nginx exposes HTTPS."; };
      maxRequestBytes = lib.mkOption { type = lib.types.ints.between 1024 67108864; default = 1048576; description = "Maximum uncompressed JSON request body."; };
      maxResponseBytes = lib.mkOption { type = lib.types.ints.between 65536 67108864; default = 8388608; description = "Response budget; must fit twelve times maxMessageBytes plus 16384 bytes."; };
      maxPageSize = lib.mkOption { type = lib.types.ints.between 1 1000; default = 100; description = "HTTP page cap, further bounded by service limits and response budget."; };
      timeoutSeconds = lib.mkOption { type = lib.types.ints.between 1 120; default = 10; description = "Upstream header/read/operation deadline in seconds."; };
      maxConnections = lib.mkOption { type = lib.types.ints.between 1 4096; default = 128; description = "Maximum accepted upstream connections; each serves one request."; };
      maxConcurrentRequests = lib.mkOption { type = lib.types.ints.between 1 1024; default = 32; description = "Maximum active HTTP requests; excess requests get 503."; };
      requestsPerMinute = lib.mkOption { type = lib.types.ints.between 1 1000000; default = 6000; description = "Node-wide fixed-window request limit, independent of proxy headers."; };
      enrollmentsPerMinute = lib.mkOption { type = lib.types.ints.between 1 10000; default = 60; description = "Additional node-wide enrollment attempt limit."; };
    };
    package = lib.mkOption {
      type = lib.types.package;
      default = import ../package.nix { inherit pkgs; application = "commons-collaboration"; };
      description = "Collaboration service and CLI package.";
    };
  };
  config = lib.mkIf cfg.enable {
    assertions = [{
      assertion = !cfg.network.enable || (cfg.network.hostName != "" &&
        (if cfg.network.enableACME then cfg.network.certificateFile == null && cfg.network.keyFile == null
         else cfg.network.certificateFile != null && cfg.network.keyFile != null));
      message = "Commons HTTPS requires a hostname and either enableACME or runtime certificate/key paths, never both.";
    } {
      assertion = !cfg.network.enable || cfg.network.maxResponseBytes >= cfg.maxMessageBytes * 12 + 16384;
      message = "Commons HTTP response budget must fit an escaped message plus metadata.";
    } {
      assertion = cfg.typingTtlSeconds <= cfg.presenceTtlSeconds;
      message = "Commons typing TTL must not exceed presence TTL.";
    }];
    users.groups.commons-members = {};
    users.groups.commons-collaboration = {};
    users.users.commons-collaboration = {
      isSystemUser = true;
      group = "commons-collaboration";
    };
    services.postgresql = {
      enable = true;
      enableTCPIP = false;
      ensureDatabases = [ "commons-collaboration" ];
      ensureUsers = [{
        name = "commons-collaboration";
        ensureDBOwnership = true;
      }];
      authentication = lib.mkBefore ''
        local commons-collaboration commons-collaboration peer
        local commons-collaboration all reject
      '';
    };
    services.dbus.enable = true;
    services.dbus.packages = [ integration policy ];
    environment.systemPackages = [ cfg.package ];
    services.nginx = lib.mkIf cfg.network.enable {
      enable = true;
      virtualHosts.${cfg.network.hostName} = {
        onlySSL = !cfg.network.enableACME;
        forceSSL = cfg.network.enableACME;
        enableACME = cfg.network.enableACME;
        sslCertificate = lib.mkIf (!cfg.network.enableACME) cfg.network.certificateFile;
        sslCertificateKey = lib.mkIf (!cfg.network.enableACME) cfg.network.keyFile;
        extraConfig = "access_log off; error_page 413 = @commons_body_too_large; client_max_body_size ${toString cfg.network.maxRequestBytes}; client_body_timeout ${toString cfg.network.timeoutSeconds}s; client_header_timeout ${toString cfg.network.timeoutSeconds}s;";
        locations."@commons_body_too_large".extraConfig = ''
          default_type application/json;
          add_header Cache-Control no-store always;
          add_header X-Content-Type-Options nosniff always;
          return 413 '{"code":"payload_too_large","message":"request exceeds configured limit"}';
        '';
        locations."/" = {
          proxyPass = "http://127.0.0.1:${toString cfg.network.port}";
          extraConfig = "proxy_request_buffering off; proxy_buffering off; proxy_read_timeout ${toString (cfg.network.timeoutSeconds + 5)}s; proxy_send_timeout ${toString (cfg.network.timeoutSeconds + 5)}s;";
        };
      };
    };
    networking.firewall.allowedTCPPorts = lib.optionals cfg.network.enable
      ([ 443 ] ++ lib.optional cfg.network.enableACME 80);
    systemd.services.commons-collaboration = {
      description = "Commons Collaboration";
      unitConfig.ConditionPathExists = "!/var/lib/commons-recovery/offline";
      wantedBy = lib.optional cfg.network.enable "multi-user.target";
      requires = [ "postgresql.service" "postgresql-setup.service" ];
      after = [ "postgresql.service" "postgresql-setup.service" ];
      environment.COMMONS_DATABASE_URL = "host=/run/postgresql user=commons-collaboration dbname=commons-collaboration";
      serviceConfig = {
        Type = "dbus";
        BusName = "org.commons.Collaboration";
        ExecStart = "${cfg.package}/bin/commons-collaboration --max-page-size ${toString cfg.maxPageSize} --max-message-bytes ${toString cfg.maxMessageBytes} --max-event-batch ${toString cfg.maxEventBatch} --retained-events ${toString cfg.retainedEvents} --wakeup-interval-seconds ${toString cfg.wakeupIntervalSeconds} --max-mentions ${toString cfg.maxMentions} --max-summary-count ${toString cfg.maxSummaryCount} --max-activity-entries ${toString cfg.maxActivityEntries} --presence-ttl-seconds ${toString cfg.presenceTtlSeconds} --typing-ttl-seconds ${toString cfg.typingTtlSeconds} --invite-ttl-seconds ${toString cfg.inviteTtlSeconds} --session-ttl-seconds ${toString cfg.sessionTtlSeconds} --max-invites ${toString cfg.maxInvites} --max-sessions-per-principal ${toString cfg.maxSessionsPerPrincipal} --max-invite-grants ${toString cfg.maxInviteGrants} ${lib.optionalString cfg.network.enable "--http-listen 127.0.0.1:${toString cfg.network.port} --http-max-request-bytes ${toString cfg.network.maxRequestBytes} --http-max-response-bytes ${toString cfg.network.maxResponseBytes} --http-max-page-size ${toString cfg.network.maxPageSize} --http-timeout-seconds ${toString cfg.network.timeoutSeconds} --http-max-connections ${toString cfg.network.maxConnections} --http-max-concurrent-requests ${toString cfg.network.maxConcurrentRequests} --http-requests-per-minute ${toString cfg.network.requestsPerMinute} --http-enrollments-per-minute ${toString cfg.network.enrollmentsPerMinute}"} ${lib.optionalString (!cfg.activityEnabled) "--disable-activity"}";
        User = "commons-collaboration";
        Group = "commons-collaboration";
        UMask = "0077";
        Restart = "on-failure";
        RestartSec = 2;
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        RestrictAddressFamilies = [ "AF_UNIX" ] ++ lib.optionals cfg.network.enable [ "AF_INET" "AF_INET6" ];
        CapabilityBoundingSet = "";
      };
    };
  };
}
