let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
in pkgs.testers.runNixOSTest {
  name = "commons-https-gateway";
  nodes.machine = { ... }: {
    imports = [ ./modules/collaboration.nix ];
    services.commons.collaboration = {
      enable = true;
      maxPageSize = 2;
      maxEventBatch = 2;
      maxMessageBytes = 128;
      network = {
        enable = true;
        hostName = "commons.test";
        certificateFile = "/var/lib/commons-test/cert.pem";
        keyFile = "/var/lib/commons-test/key.pem";
        maxRequestBytes = 4096;
        maxResponseBytes = 65536;
        timeoutSeconds = 10;
        maxConcurrentRequests = 2;
        maxConnections = 8;
        requestsPerMinute = 200;
        enrollmentsPerMinute = 8;
      };
    };
    users.users.alice = { isNormalUser = true; uid = 1100; extraGroups = [ "commons-members" ]; };
    networking.hosts."127.0.0.1" = [ "commons.test" ];
    environment.systemPackages = [ pkgs.openssl (pkgs.python3.withPackages (ps: [ ps.jsonschema ])) ];
    environment.etc."commons-gateway-test.py".source = ../tests/gateway.py;
    environment.etc."commons-openapi.json".source = ../applications/collaboration/api/openapi.json;
    systemd.services.commons-test-certificate = {
      before = [ "nginx.service" ];
      requiredBy = [ "nginx.service" ];
      serviceConfig = { Type = "oneshot"; RemainAfterExit = true; UMask = "0077"; };
      script = ''
        mkdir -p /var/lib/commons-test
        ${pkgs.openssl}/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 1 \
          -keyout /var/lib/commons-test/key.pem -out /var/lib/commons-test/cert.pem \
          -subj /CN=commons.test -addext subjectAltName=DNS:commons.test >/dev/null
        chown root:nginx /var/lib/commons-test /var/lib/commons-test/*.pem
        chmod 0750 /var/lib/commons-test
        chmod 0640 /var/lib/commons-test/*.pem
      '';
    };
    system.stateVersion = "26.05";
  };
  testScript = ''
    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("commons-collaboration.service")
    machine.wait_for_unit("nginx.service")
    machine.wait_for_open_port(443)
    machine.succeed("commonsctl bind-user alice")
    machine.succeed("python3 /etc/commons-gateway-test.py", timeout=120)
    status, output = machine.execute("su -s /bin/sh commons-collaboration -c \"commons-collaboration --database-url 'host=/run/postgresql user=commons-collaboration dbname=commons-collaboration' --http-listen 0.0.0.0:9000\" 2>&1")
    assert status != 0 and "HTTP listener must use a nonzero loopback port" in output, output
  '';
}
