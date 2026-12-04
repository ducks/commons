# Commons

A Linux-based operating environment for content and collaboration.

Applications are independently built Rust services and clients. NixOS assembles
their systemd lifecycle, Linux identities, storage and D-Bus integration.
Use existing Linux facilities before introducing a Commons-specific framework.

This repository starts a focused implementation. The previous DiscourseOS
experiment remains in ../discourse-os; its features have not been migrated here.

## Development

Enter `nix-shell`, then use `make test`, `make lint` and `make install-hooks`.

## Documents

`applications/documents` is one Cargo package with:
- `src/lib.rs`: file operations and the `org.commons.Documents1` interface.
- `src/main.rs`: the `commons-documents` D-Bus service.
- `src/bin/documentsctl.rs`: its CLI client.

Import `nix/modules/documents.nix` and enable
`services.commons.documents.enable = true;`. Add permitted local users to
the `commons-documents` supplementary group, then start a new login session.

The first CLI call activates the service:

```sh
printf 'Hello from Commons\n' | documentsctl create welcome.txt
documentsctl list
documentsctl read welcome.txt
```

Documents are service-owned ordinary files in `/var/lib/commons-documents`.
The directory is 0700 and documents are 0600. Group members access the
shared library through D-Bus, not directly through the filesystem.
Root also has access. The system bus enforces membership; session mode is
only for isolated development and does not exercise the system bus policy.
An unauthorized client may trigger D-Bus activation, but cannot execute
document operations. Activation itself is not treated as privileged.

This first slice supports immutable creation, reading and listing, with a
1 MiB UTF-8 document limit and simple names. Creation never replaces an
existing document and synchronizes the file and containing directory.
A failure after publication can leave the document present; inspect it
before retrying. Storage must remain private to the service account.
It is not yet a multi-tenant document system: no per-document ACLs, editing,
revision history, remote authentication, attachment sharing or graphical UI.
Listings are not paginated yet.

Run `make vm-test` to exercise real NixOS D-Bus activation, allowed and
denied users, private storage, reactivation and persistence across reboot.
Requires Nix and KVM. No host services or accounts are installed by the test.

## Product plan

Remote community participation is qualified; backup/restore and alpha preparation are next.
Commons is an independent product with no Discourse compatibility requirement.

See [.arf/SPEC.md](.arf/SPEC.md) for the product and architecture,
[.arf/ROADMAP.md](.arf/ROADMAP.md) for implementation slices, and
[.arf/README.md](.arf/README.md) for the in-repository ARF workflow.
Documents, collaboration identities, and conversation metadata/access rules
and shared message operations are implemented, along with CLI/API chat and forum
workflows and persistent profiles/settings with notification policy. A native
Tauri/Svelte desktop provides chat, forum and settings views. Alpha qualification
remains pending.

## Collaboration identity service

The first collaboration slice is implemented: Linux principal bindings,
administrative disable/rebind, current-user lookup and database readiness.
See [the service guide](applications/collaboration/README.md) for provisioning
and lifecycle constraints. Run `make collaboration-vm-test` for its real
PostgreSQL, D-Bus and NixOS checks.

Channels, forum spaces and topics now share scoped membership rules. Topics
inherit their space's access; channels have their own membership. The CLI
supports creation, permission changes and filtered pagination. See
[the access API guide](applications/collaboration/ACCESS.md) for commands,
roles, cursor behavior and schema upgrade requirements.

See [the message API guide](applications/collaboration/MESSAGES.md) for typed
user/bot/system content, retries, editing, tombstones and revision history.

[The delivery guide](applications/collaboration/DELIVERY.md) covers durable
catch-up, access-loss markers, per-user read state and restart recovery.

[The chat guide](applications/collaboration/CHAT.md) covers channel composition,
explicit mentions, unread summaries and expiring presence/typing leases.

[The forum guide](applications/collaboration/FORUM.md) covers atomic topic
creation, shared replies and revision-checked close/reopen/rename operations.

[Profiles and settings](applications/collaboration/SETTINGS.md) documents private
preferences, scoped public profiles, notification decisions and timezone formatting.

## Native desktop

Enable `programs.commons.desktop.enable` from `nix/modules/desktop.nix` and launch
Commons from the desktop entry. Local access needs the collaboration service and
a bound Linux user; remote communities use HTTPS invitations and device sessions.
See [the desktop guide](applications/desktop/README.md) for installation, behavior,
security boundaries and limitations. `make desktop-check` checks the host and UI;
`make desktop-vm-test` exercises two real Linux users in packaged native windows
and captures screenshots. `make desktop-connections-vm-test` exercises remote
connections with two HTTPS nodes, a native desktop and Linux Secret Service.

## Network direction

A [bootable QEMU demo](DEMO.md) is available with a native desktop, local HTTPS
community and invitation guide. `make network-vm-test` exercises two independent
participants against a third server VM, including reboots and access loss. The
[network plan](.arf/NETWORK.md) covers invite-based accounts, HTTPS access and
saved desktop connections. `commonsctl node-identity` now exposes stable node
and community IDs, persisted in schema 8. Remote sessions and an optional [HTTPS API](applications/collaboration/NETWORK.md)
are implemented. The desktop supports local D-Bus and isolated remote community
connections, with saved credentials in Linux Secret Service. Multi-client
qualification and the demo complete slice 014. See
[remote identity](applications/collaboration/REMOTE.md).
