# Collaboration identity foundation

This service provides local and remote human identity, service readiness and
administrative binding. Remote sessions are described in [REMOTE.md](REMOTE.md). Conversations and scoped membership are described in [ACCESS.md](ACCESS.md).
Shared messages are described in [MESSAGES.md](MESSAGES.md).
Profiles and preferences are described in [SETTINGS.md](SETTINGS.md).
The native client is described in [the desktop guide](../desktop/README.md).

Import `nix/modules/collaboration.nix` and enable:

```nix
services.commons.collaboration.enable = true;
users.users.alice.extraGroups = [ "commons-members" ];
```

The module provisions a non-login service user, private PostgreSQL database,
local peer authentication and D-Bus activation. It does not provision human
accounts or automatically bind every eligible user.

## Provisioning and use

As root:

```sh
commonsctl ready
commonsctl bind-user alice
```

Binding returns JSON containing an opaque principal UUID, Linux account name
and UID. Repeating an enabled, unchanged binding returns the same identity.
The user can then run:

```sh
commonsctl whoami
commonsctl ready
```

GetCurrentUser has no caller-supplied identity argument. The service asks the
system bus for the sender's authenticated UID and checks the current NSS
account, current group membership and enabled database binding for each call.
Readiness returns supported schema version 9, after a database query; it is
available to root or a currently bound eligible user.

## Disable and rebind

Before removing or changing a Linux account, root must disable its principal:

```sh
commonsctl disable-user PRINCIPAL_UUID
```

Disabled bindings cannot be silently re-enabled by bind-user. After deliberately
changing the OS account, explicitly rebind with the prior UID:

```sh
commonsctl rebind-user PRINCIPAL_UUID NEW_ACCOUNT EXPECTED_OLD_UID
```

The principal must be disabled, its stored UID must match the expected value,
and the new account must belong to commons-members. This preserves the principal
ID. The same operation can explicitly re-enable an unchanged account.

All previously used account names and UIDs remain reserved to their original
principal. Rebinding cannot transfer another principal's reserved identity.
No automatic reservation deletion or reassignment is implemented.

Linux cannot identify a newly recreated account that has exactly the same UID
and name as its predecessor. Administrators must disable Commons access before
account deletion/reuse. Historical reservations detect conflicting associations,
not invisible account recreation. Root controls this machine and is trusted.

D-Bus may activate the service for a caller whose subsequent request is denied.
Group access alone is insufficient: an enabled explicit principal is required.
Membership changes are rechecked through NSS, not cached solely on the bus.

## Persistence and failures

The service exclusively owns database `commons-collaboration`. Peer authentication
allows its matching service account; other local database roles are rejected for
this database. The module does not enable PostgreSQL TCP listening.

Startup creates schema version 9 or migrates versions 1-8 to 9 transactionally under
a database advisory lock. A partial migration rolls back. Unknown versions,
including zero, fail startup rather than altering the database. Repeated startup
at version 9 does not recreate or replace identities.

Database connection loss exits the process so systemd can restart it; requests
during recovery fail explicitly. PostgreSQL remains authoritative. Do not
downgrade across schema changes without a compatible database backup.

The initial implementation serializes operations on one database connection.
There is no pooling or performance claim yet. Service account credentials are
not human identities, and clients never receive database access.

## Validation

`make collaboration-vm-test` boots real NixOS, PostgreSQL and D-Bus. It checks
migration rollback, schema rejection, two users, unbound/disabled/nonmember
denial, spoofed calls, root-only administration, identity conflicts, explicit
rebind, historical reservations, database failure recovery and reboot persistence.

`make test` checks the workspace and Documents regression tests. It does not
substitute for the identity VM test.

[DELIVERY.md](DELIVERY.md) documents durable catch-up, access-loss markers,
read positions, retention and payload-free wakeups.

[CHAT.md](CHAT.md) describes explicit mentions, unread summaries and bounded
ephemeral presence/typing on the shared message foundation.

[FORUM.md](FORUM.md) describes atomic topic creation, shared replies and
revision-checked topic moderation.

## Node identity

`commonsctl node-identity` returns the installation's `node_id` and
`community_id` as UUID strings. Root and enabled, eligible local humans can read
them through `GetNodeIdentity`. They contain no account or membership data.
Schema 8 generates both IDs once in the migration transaction. Restart and
backup/restore preserve them; a missing identity on an existing schema fails
startup instead of silently creating another node. Keep a matched database
backup when upgrading; schema 7 binaries reject schema 8 databases.

One community per installation is the initial network model. These IDs prepare
that boundary; they do not enable remote access. Remote accounts and invitations are now implemented internally (see [REMOTE.md](REMOTE.md));
the optional [HTTPS adapter](NETWORK.md) now provides direct network access. See ../../.arf/NETWORK.md for the staged contract.
Do not run an independent writable clone of a restored database under the same
identity. IDs are not authentication credentials or signing keys.
