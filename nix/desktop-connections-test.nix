let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
  desktop = import ./desktop-package.nix { inherit pkgs; };
  # Disposable fixture keys only, never deployment credentials.
  certificates = pkgs.runCommand "commons-client-test-certificates" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir -p $out
    openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -keyout ca-key.pem -out $out/ca.pem -subj /CN=CommonsFixtureCA -addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign,cRLSign
    openssl req -newkey rsa:2048 -nodes -keyout $out/key.pem -out server.csr -subj /CN=alpha
    printf 'basicConstraints=critical,CA:FALSE\nsubjectAltName=DNS:alpha,DNS:beta\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n' > server.ext
    openssl x509 -req -in server.csr -CA $out/ca.pem -CAkey ca-key.pem -CAcreateserial -out $out/cert.pem -days 3650 -extfile server.ext
    openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -keyout $out/untrusted-key.pem -out $out/untrusted.pem -subj /CN=alpha -addext subjectAltName=DNS:alpha
  '';
  server = name: { ... }: {
    imports = [ ./modules/collaboration.nix ];
    services.commons.collaboration = {
      enable = true;
      network = {
        enable = true; hostName = name;
        certificateFile = "${certificates}/cert.pem";
        keyFile = "${certificates}/key.pem";
      };
    };
    services.nginx.virtualHosts.untrusted = {
      onlySSL = true;
      listen = [{ addr = "0.0.0.0"; port = 444; ssl = true; }];
      sslCertificate = "${certificates}/untrusted.pem";
      sslCertificateKey = "${certificates}/untrusted-key.pem";
      locations."/".proxyPass = "http://127.0.0.1:4891";
    };
    services.nginx.virtualHosts.future-protocol = {
      onlySSL = true;
      listen = [{ addr = "0.0.0.0"; port = 445; ssl = true; }];
      sslCertificate = "${certificates}/cert.pem";
      sslCertificateKey = "${certificates}/key.pem";
      locations."/".return = "200 '${builtins.toJSON {
        node_id = "00000000-0000-4000-8000-000000000001";
        community_id = "00000000-0000-4000-8000-000000000002";
        protocol_version = 999; capabilities = [];
        limits = { max_request_bytes = 1024; max_response_bytes = 65536; max_page_size = 1; max_message_page_size = 1; max_event_batch = 1; max_message_bytes = 128; request_timeout_seconds = 10; max_connections = 8; max_concurrent_requests = 2; requests_per_minute = 6000; enrollments_per_minute = 60; };
      }}'";
    };
    services.nginx.virtualHosts.interrupted-enrollment = {
      onlySSL = true;
      listen = [{ addr = "0.0.0.0"; port = 446; ssl = true; }];
      sslCertificate = "${certificates}/cert.pem";
      sslCertificateKey = "${certificates}/key.pem";
      locations."/v1/node".proxyPass = "http://127.0.0.1:4891";
      locations."/v1/enroll".return = "444";
    };
    services.nginx.virtualHosts.rate-limited = {
      onlySSL = true;
      listen = [{ addr = "0.0.0.0"; port = 447; ssl = true; }];
      sslCertificate = "${certificates}/cert.pem";
      sslCertificateKey = "${certificates}/key.pem";
      extraConfig = "access_log /var/log/nginx/cooldown.log combined;";
      locations."/" = { return = "429"; extraConfig = "add_header Retry-After 2 always;"; };
    };
    networking.firewall.allowedTCPPorts = [ 444 445 446 447 ];
    users.users.operator = { isNormalUser = true; uid = 1100; extraGroups = [ "commons-members" ]; };
    system.stateVersion = "26.05";
  };
in pkgs.testers.runNixOSTest {
  name = "commons-desktop-connections";
  nodes = {
    alpha = server "alpha";
    beta = server "beta";
    client = { ... }: {
      imports = [ ./modules/desktop.nix ];
      programs.commons.desktop = { enable = true; package = desktop; };
      security.pki.certificateFiles = [ "${certificates}/ca.pem" ];
      users.users.alice = { isNormalUser = true; uid = 1100; };
      environment.systemPackages = with pkgs; [ python3 dbus glib libsecret gnome-keyring xorg.xwininfo xdotool scrot ];
      environment.etc."native_desktop.py".source = ../tests/native_desktop.py;
      environment.etc."native_keyring.py".source = ../tests/native_keyring.py;
      environment.etc."desktop-connections.py".source = ../tests/desktop-connections.py;
      environment.etc."desktop-recovery.py".source = ../tests/desktop-recovery.py;
      fonts.packages = [ pkgs.noto-fonts ];
      systemd.services.desktop-alice = {
        wantedBy = [ "multi-user.target" ];
        serviceConfig = { User = "alice"; RuntimeDirectory = "commons-test-alice"; };
        path = with pkgs; [ xorg.xorgserver openbox dbus webkitgtk_4_1 gnome-keyring ];
        environment = {
          DISPLAY = ":11"; XDG_RUNTIME_DIR = "/run/commons-test-alice";
          TAURI_WEBVIEW_AUTOMATION = "true"; LIBGL_ALWAYS_SOFTWARE = "1";
          WEBKIT_DISABLE_DMABUF_RENDERER = "1";
        };
        script = ''
          Xvfb :11 -screen 0 1280x1000x24 -nolisten tcp -ac &
          for attempt in $(seq 1 100); do test -S /tmp/.X11-unix/X11 && break; sleep 0.1; done
          openbox &
          exec dbus-run-session -- ${pkgs.bash}/bin/bash -c 'printf fixture-password | gnome-keyring-daemon --unlock --components=secrets --control-directory=/run/commons-test-alice/keyring; echo "$DBUS_SESSION_BUS_ADDRESS" > /run/commons-test-alice/bus-address; exec WebKitWebDriver --port=4445 --host=127.0.0.1'
        '';
      };
      virtualisation.memorySize = 6144;
      virtualisation.cores = 4;
      system.stateVersion = "26.05";
    };
  };
  testScript = ''
    import json, shlex
    start_all()
    seed = {}
    for name, server in [("alpha", alpha), ("beta", beta)]:
      server.wait_for_unit("commons-collaboration.service")
      server.wait_for_unit("nginx.service")
      server.succeed("commonsctl bind-user operator")
      def call(*args):
        return json.loads(server.succeed("su -s /bin/sh operator -c " + shlex.quote("commonsctl " + shlex.join(args))))
      channel = call("create-channel", name + " workshop")
      space = call("create-space", name + " discussions")
      invite = json.loads(server.succeed("commonsctl issue-invite --scope " + channel["id"] + " --scope " + space["id"]))
      desktop_invite = json.loads(server.succeed("commonsctl issue-invite --desktop-origin https://" + name + " --scope " + channel["id"] + " --scope " + space["id"]))
      exported_status = json.loads(server.succeed("commonsctl invite-status " + desktop_invite["invite_id"]))
      assert exported_status["expires_at_ms"] == desktop_invite["expires_at_ms"]
      seed[name] = {"invite":invite,"desktop_invite":desktop_invite,"channel":channel,"space":space}
    client.wait_for_unit("desktop-alice.service")
    client.wait_for_open_port(4445, timeout=60)
    client.succeed("printf %s " + shlex.quote(json.dumps(seed)) + " > /tmp/connections-seed.json")
    client.succeed("PYTHONPATH=/etc python3 /etc/desktop-connections.py", timeout=600)
    records = json.loads(client.succeed("cat /home/alice/.config/org.commons.Desktop/connections.json"))
    principal = records[0]["principal_id"]
    recovery = {}
    for name in ("replacement", "resume", "missing", "final", "temporary", "temporary_replacement"):
      recovery[name] = json.loads(beta.succeed("commonsctl issue-invite --desktop-origin https://beta --target-principal " + shlex.quote(principal)))
    for name in ("wrong", "wrong_resume"):
      recovery[name] = json.loads(beta.succeed("commonsctl issue-invite --desktop-origin https://beta --scope " + seed["beta"]["channel"]["id"]))
    recovery["control"] = json.loads(alpha.succeed("commonsctl issue-invite --desktop-origin https://alpha --scope " + seed["alpha"]["channel"]["id"]))
    client.succeed("printf %s " + shlex.quote(json.dumps(recovery)) + " > /tmp/recovery-seed.json")
    client.succeed("PYTHONPATH=/etc python3 /etc/desktop-recovery.py", timeout=600)
    for name in ("wrong", "wrong_resume", "replacement", "resume", "missing", "final", "temporary", "temporary_replacement"):
      status = json.loads(beta.succeed("commonsctl invite-status " + recovery[name]["invite_id"]))
      assert status["consumed_principal"]
      if not name.startswith("wrong"): assert status["consumed_principal"] == principal
    query = "SELECT count(*) FROM remote_sessions WHERE NOT revoked"
    assert beta.succeed("su -s /bin/sh commons-collaboration -c " + shlex.quote("psql -d commons-collaboration -At -c " + shlex.quote(query))).strip() == "0"
    assert alpha.succeed("wc -l < /var/log/nginx/cooldown.log").strip() == "2"
    client.copy_from_vm("/tmp/commons-screenshots", "screenshots")
    # Native removal revoked the device session and never allocated a server Unix account.
    for server in (alpha, beta):
      query = "SELECT count(*) FROM principals WHERE identity_mode='remote' AND (account IS NOT NULL OR linux_uid IS NOT NULL)"
      assert server.succeed("su -s /bin/sh commons-collaboration -c " + shlex.quote("psql -d commons-collaboration -At -c " + shlex.quote(query))).strip() == "0"
    query = "SELECT count(*) FROM remote_sessions WHERE NOT revoked"
    assert alpha.succeed("su -s /bin/sh commons-collaboration -c " + shlex.quote("psql -d commons-collaboration -At -c " + shlex.quote(query))).strip() == "0"
  '';
}
