let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
  evaluate = network: (import (pkgs.path + "/nixos/lib/eval-config.nix") {
    inherit pkgs;
    modules = [ ./modules/collaboration.nix {
      services.commons.collaboration = { enable = true; inherit network; };
      security.acme = { acceptTerms = true; defaults.email = "test@example.test"; };
      system.stateVersion = "26.05";
    } ];
  }).config;
  # NixOS assertion messages can refer to values that exist only on failure.
  valid = config: builtins.all (a: a.assertion || !(pkgs.lib.hasPrefix "Commons " a.message)) config.assertions;
  base = { enable = true; hostName = "community.test"; };
  manual = base // { certificateFile = "/run/tls/cert.pem"; keyFile = "/run/tls/key.pem"; };
  managed = evaluate (base // { enableACME = true; });
  external = evaluate manual;
  local = evaluate { enable = false; };
in
assert valid managed;
assert valid external;
assert valid local;
assert !(valid (evaluate base));
assert !(valid (evaluate (manual // { enableACME = true; })));
assert !(valid (evaluate (manual // { keyFile = null; })));
assert !(valid (evaluate (manual // { hostName = ""; })));
assert builtins.elem 80 managed.networking.firewall.allowedTCPPorts;
assert builtins.elem 443 managed.networking.firewall.allowedTCPPorts;
assert !(builtins.elem 80 external.networking.firewall.allowedTCPPorts);
assert builtins.elem 443 external.networking.firewall.allowedTCPPorts;
assert !local.services.nginx.enable;
assert managed.services.nginx.virtualHosts."community.test".forceSSL;
assert external.services.nginx.virtualHosts."community.test".onlySSL;
"Commons TLS configuration checks passed"
