{ ... }:
{
  imports = [ ../../nix/modules/desktop.nix ];
  programs.commons.desktop.enable = true;
  services.gnome.gnome-keyring.enable = true;
  # Keep your existing desktop, display manager, users, and login configuration.
  # No local collaboration service or server Linux account is needed to join.
}
