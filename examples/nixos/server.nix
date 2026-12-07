{ pkgs, ... }:
{
  imports = [ ../../nix/modules/collaboration.nix ];

  services.commons.collaboration = {
    enable = true;
    network = {
      enable = true;
      hostName = "community.example.org";
      enableACME = true;
    };
  };

  # Set your contact and accept your CA's terms before rebuilding.
  security.acme.acceptTerms = true;
  security.acme.defaults.email = "admin@example.org";

  # Add your SSH keys or other login configuration in your host configuration.
  # This account creates and owns scopes; it does not receive root access here.
  users.users.operator = {
    isNormalUser = true;
    extraGroups = [ "commons-members" ];
  };
  environment.systemPackages = [ pkgs.curl pkgs.jq ];
}
