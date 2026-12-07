# Commons collaboration alpha qualification

The supported evaluation environment is Linux/NixOS with PostgreSQL, system D-Bus,
and a Tauri/GTK desktop. Local access uses explicit Linux bindings. Remote access
uses direct HTTPS community connections and device sessions. Communities do not
federate. There is no Discourse compatibility layer, browser frontend, standalone
ISO or qualified VirtualBox image. This document is a qualification runbook, not
a published release announcement.

For installation on existing hosts rather than demo VMs, follow [INSTALL.md](INSTALL.md).

## Reproduce the acceptance evidence

From the pinned repository checkout on a Nix/KVM host:

```sh
nix-shell --run 'make lint && make test'
nix-shell --run 'make collaboration-vm-test'
nix-shell --run 'make desktop-vm-test'
nix-shell --run 'make remote-identity-vm-test && make gateway-vm-test'
nix-shell --run 'make desktop-connections-vm-test && make network-vm-test'
nix-shell --run 'make recovery-vm-test'
nix-shell --run 'make installation-config-test && make installation-vm-test'
nix-shell --run 'make demo-build && make demo-vm-test'
```

The collaboration suite covers two humans and a bot, truthful message kinds,
permissions, retries/concurrency, revisions, pagination, mentions, forum moderation,
settings, restart and reboot. The native desktop suite covers those interfaces,
access loss, unsafe content, non-default settings and wide/narrow screenshots.
The network suites add separate machines, TLS/identity rejection, keyring sessions,
outages, uncertain sends, device revocation and expiry. Recovery uses a fresh VM
and explicit identity reconciliation, as described in [RECOVERY.md](RECOVERY.md).

The Nix tests use disposable fixture credentials and content. Production routine
logs must not contain bearer secrets or message bodies. Do not archive private
database dumps with public test evidence. Screenshots deliberately show synthetic
content; inspect them before sharing. Test-driver command logs may show fixture
text, unlike service logs.

See each `.arf/specs/` evidence record for the exact passing outputs and limitations.
See [DEMO.md](DEMO.md) for the measured small-fixture resources. Those observations
exclude shared Nix-store disk usage and do not establish production capacity.
Service and network bounds are configurable through
`services.commons.collaboration`; descriptions live in `nix/modules/collaboration.nix`.
Desktop limits and credential requirements are in `applications/desktop/README.md`.

## Show that this is Linux, not just a web page

The [scripted network presentation](NETWORK-DEMO.md) now automates joining, chat,
forum replies and a service outage across two visible VMs. It pauses for narration
and leaves both machines open for hands-on use.

Use disposable data and rehearse this sequence before recording:

1. Start `./scripts/run-demo` and show the Linux boot into Openbox.
2. Show the Commons launcher/window, terminal and the architecture diagram in README.
3. Join the fixture community with the invitation. Avoid recording the secret field.
4. In the guest terminal, run `systemctl status commons-collaboration` and
   `sudo commonsctl node-identity`. Explain that systemd manages the service and
   D-Bus authenticates local callers; remote users use HTTPS device sessions.
5. Create the maintenance marker with `sudo install -d -m 700 /var/lib/commons-recovery`
   and `sudo touch /var/lib/commons-recovery/offline`, then run
   `sudo systemctl stop commons-collaboration` and show the disconnected client.
   The unit condition prevents D-Bus reactivation. Remove the marker with
   `sudo rm /var/lib/commons-recovery/offline`, start the service and reconnect.
6. For a network presentation, use separately provisioned participant machines
   against one evaluation node. Show chat and forum replies arriving on both.
   The single-VM demo is not two independent machines; the network test supplies
   that automated evidence. Do not expose its fixture TLS keys to real users.
7. Reboot and reconnect to the same identity and content with the saved keyring.
8. Explain the recovery rehearsal and remaining platform limitations.

A real screen recording of this sequence would show the system boundaries better
than a screenshot slideshow. No such live recording is claimed by this runbook.

## Release discipline

Before a public evaluation cut, review all evidence and known limitations, rehearse
recovery with your deployment configuration, and confirm no fixture secrets or
private artifacts are included. Create a fresh release branch from main, assign a
YYYYMMDD version, update package metadata, run the acceptance suite, merge --no-ff,
and tag that release. Publishing/pushing is a separate action. No release tag or
published artifact is implied by completion of this qualification slice.
