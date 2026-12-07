# Install a Commons community on NixOS

This installs the current experimental service on an existing NixOS machine and
connects a second Linux desktop. It is not an OS installer or a hosted service.
Use an evaluation community first. The server needs no graphical environment;
participants need no Linux accounts on that server.

The installation examples contain no seeded conversations, fixture certificates,
passwords, autologin, passwordless sudo, or WebKit automation. Keep your normal
host configuration, SSH access, disks, users, and desktop settings.

## 1. Prepare the server

You need root access to a NixOS host and a DNS name you control. Point its A record
and, if present, AAAA record to this host. Both must actually reach the server.
Allow inbound TCP 80 and 443 through any provider firewall/NAT. The module opens
these ports in the NixOS firewall when ACME is enabled. Port 80 serves the ACME
HTTP-01 challenge and redirects other requests to HTTPS. Clients must use HTTPS
directly; never send invitation or session secrets to an HTTP URL.

Check out a reviewed Commons commit under `/etc/nixos/commons`:

```sh
sudo git clone https://github.com/ducks/commons.git /etc/nixos/commons
sudo git -C /etc/nixos/commons checkout <reviewed-commit>
```

Use a commit containing this guide and `examples/nixos/`. No release is tagged
yet. Keep the checkout intact: the modules build packages from its Rust and UI
sources. Copying just one module into another directory breaks its relative imports.

Import `/etc/nixos/commons/examples/nixos/server.nix` from your host configuration.
Read the example first, then override its placeholders in the host configuration:

```nix
{ lib, ... }:
{
  imports = [ ./commons/examples/nixos/server.nix ];
  services.commons.collaboration.network.hostName = lib.mkForce "community.your-domain.tld";
  security.acme.defaults.email = lib.mkForce "you@your-domain.tld";
  # Review your CA's terms before retaining acceptTerms = true in the example.
}
```

The example creates an ordinary `operator` account in `commons-members`, without
a password, SSH keys, or sudo privileges. Root can run provisioning commands as
that account. If you want interactive operator login, configure it using your
normal host policy. Do not replace your existing administrative account.

The default package uses the host's nixpkgs. Acceptance is tested against revision
`da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36` (see `shell.nix` for URL/hash).
Other nixpkgs revisions may require adjustments. Existing PostgreSQL installations
must be reviewed before applying the module: it adds its database, service role,
and database-specific peer authentication rules, and defaults TCP access off.

```sh
sudo nixos-rebuild build
sudo nixos-rebuild switch
sudo systemctl status commons-collaboration nginx
sudo systemctl status acme-order-renew-community.your-domain.tld.service
curl --fail https://community.your-domain.tld/v1/node
```

NixOS obtains and renews the certificate and reloads nginx after replacement.
Initial nginx startup can use a temporary untrusted certificate while issuance
is pending. Wait for a successful verified `curl`; do not bypass certificate
verification. If issuance fails, inspect the ACME unit journal and DNS/firewall
configuration. Provider rate limits and public DNS are outside Commons' control.

The response contains `node_id` and `community_id`. Record them privately with
your installation inventory. Rebuild/reboot should preserve them. PostgreSQL
stores the community; the Nix checkout is not a data backup.

### Existing certificate management

Instead of ACME, set these overrides:

```nix
services.commons.collaboration.network = {
  enableACME = lib.mkForce false;
  certificateFile = "/var/lib/commons-tls/fullchain.pem";
  keyFile = "/var/lib/commons-tls/key.pem";
};
```

Supply both runtime files before nginx starts; they must match the configured
hostname and a CA trusted by clients. Use root:nginx ownership, directory mode
0750 and file mode 0640 with the default nginx account. Preserve permissions and
reload nginx when renewing. Private keys must not be stored in the checkout or
Nix store. ACME and manual paths together fail configuration validation.
Manual mode opens only 443 and does not manage renewal.

## 2. Bind the operator and create scopes

There is no global web administrator role. Root manages identities and invitations;
the bound operator owns the channels and forum spaces they create. Remote members
receive explicit member/moderator permissions within selected scopes.

Open a root shell on the server:

```sh
sudo -i
umask 077
commonsctl ready
commonsctl bind-user operator
runuser -u operator -- commonsctl whoami
install -d -m 700 /root/commons-admin
runuser -u operator -- commonsctl create-channel Workshop > /root/commons-admin/channel.json
runuser -u operator -- commonsctl create-space Ideas > /root/commons-admin/space.json
```

Binding an unchanged enabled account is safe to repeat. Scope creation is not
idempotent: run it once. After an interrupted command, inspect
`runuser -u operator -- commonsctl chats` and `... commonsctl spaces` before
creating anything again. Existing names are not unique identifiers.

Issue a member invitation, still in that root shell:

```sh
commonsctl issue-invite \
  --scope "$(jq -r .id /root/commons-admin/channel.json)" \
  --scope "$(jq -r .id /root/commons-admin/space.json)" \
  > /root/commons-admin/invite.json
```

The file includes a one-time `secret`, invitation ID, expiry, node ID and community
ID. Deliver it privately along with the HTTPS address. Do not paste it into a
public issue, recording, URL, or shell argument. Send one invitation per person;
default expiry is 24 hours. Delete the secret file after successful delivery and
redemption, retaining the non-secret invitation/principal IDs if needed for support.

For a single paste into the desktop, add
`--desktop-origin https://community.example.org` to `issue-invite`. Share the
complete output privately. Participants choose **Join a community**, paste the
invitation, review the hostname, and join. The existing JSON format remains the
default when this option is omitted.

Invitations do not grant ownership. Add `--role moderator` only when moderation
of the listed scopes is intended. With no scopes the account has no existing
content access. See [remote administration](applications/collaboration/REMOTE.md)
for invitation status, lost enrollment responses, pairing another device,
revocation, and disabling an account.

## 3. Install and connect a desktop

On a separate NixOS machine with an existing graphical login, check out the same
reviewed Commons commit and import `examples/nixos/desktop.nix` into that host's
configuration. Rebuild, then log out and back in. The example installs the native
application and enables GNOME Keyring. It does not replace your desktop or create
any users. It does not enable the collaboration server.

Launch **Commons** from the application menu, or run `commons-desktop` as your
normal desktop user:

1. Select **Add community** and enter the HTTPS origin, without an API path.
2. Select **Inspect community** and compare the node/community IDs with the
   installation inventory supplied by the operator.
3. Enter the invitation's `secret` and a device name; select **Accept identity and join**.
4. Open **Workshop** and send a message. Open **Forum**, select **Ideas**, and
   create a topic to verify both workflows.
5. Select **Save session** on the joined connection if you want it to survive
   closing the application. You can also select **Save session in Linux keyring**
   before joining. The default keyring must already be unlocked.

Password-based graphical login can unlock a matching keyring through PAM.
Autologin or a custom window manager may need manual keyring creation/unlock with
your normal secret-service tools. Commons does not prompt for or store a keyring
password. If saving fails, the current in-memory session still works, but do not
assume it will survive closing the app. See [desktop credentials](applications/desktop/README.md).

The **This computer** workspace needs a separately configured local service;
an unavailable local workspace does not prevent remote participation. There is
no ordinary browser client. Opening the community address in a browser is not
the desktop application.

## 4. Operate and update

- Confirm `systemctl list-timers 'acme*'` includes certificate renewal and monitor
  failures. The manual-certificate alternative uses your own renewal tooling.
- Back up the database with `scripts/backup-collaboration` from a root shell;
  keep backups off-host and private. Read [RECOVERY.md](RECOVERY.md) and rehearse
  restoration before relying on the installation. That guide covers explicit
  local identity reconciliation and remote-session revocation after restore.
- Before updating the checkout, take a backup and read schema compatibility
  notes. Build before switching. NixOS generation rollback does not roll back
  PostgreSQL data; an older binary may reject a newer schema.
- Keep public exposure limited to nginx. The API upstream is loopback-only;
  participants never receive PostgreSQL credentials or server Unix accounts.
- Device sessions expire absolutely (default 30 days). Use a pairing invitation
  for the existing principal rather than a new-member invitation when replacing
  an expired or lost device session. As root, `commonsctl remote-members` finds
  principal IDs and `commonsctl device-sessions PRINCIPAL_UUID` lists retained
  session IDs and status. These lists are paginated; follow `next_after` with
  `--after`. See [remote administration](applications/collaboration/REMOTE.md).

## Qualification boundary

`nix-shell --run 'make installation-vm-test'` uses these examples on fresh VMs.
Test-only overlays supply a local Pebble ACME authority and native UI automation.
It exercises real HTTP-01 issuance/renewal, verified HTTPS, operator provisioning,
invitation enrollment, chat/forum use, and persistence across a server reboot.
It does not request public certificates, configure real DNS/NAT, deploy to your
host, or qualify arbitrary desktop/keyring and nixpkgs combinations.
The test saves native chat, forum, and post-restart captures under
`result-installation-test/commons-screenshots/`.
