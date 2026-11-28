let base = import ../shell.nix {}; pkgs = import (builtins.fetchTarball {
  url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
  sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
}) {}; in pkgs.mkShell {
  inputsFrom = [ base ];
  packages = with pkgs; [ nodejs pkg-config wrapGAppsHook3 ];
  buildInputs = with pkgs; [ gtk3 webkitgtk_4_1 libsoup_3 librsvg openssl ];
}
