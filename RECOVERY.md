# Collaboration backup and recovery

This procedure targets the NixOS collaboration module, PostgreSQL 17 and schema 9.
Use the same Commons revision, PostgreSQL major version and reviewed configuration
as the source. Restore on an isolated replacement host. Keep the old node offline
before making the replacement available at the original HTTPS address. Never run
two writable nodes with the same restored community identity.

## What a backup contains

The collaboration database includes node/community IDs, principal IDs, Linux
account bindings, memberships, messages/history, retry keys, read positions,
settings and hashed invitations/device sessions. `pg_dump` captures one consistent
snapshot while the service runs. Writes committed after that snapshot are not in
it. Copy the archive off the machine, encrypt it with your normal backup tooling,
and verify the transfer checksum. An archive contains private content even though
it stores hashes rather than plaintext bearer tokens.

Keep the matching source revision, NixOS configuration, PostgreSQL version, TLS
configuration and an independently reviewed account/membership inventory with the
backup. Do not put TLS keys or archives into this repository or the Nix store.
Documents files, Linux home directories, desktop connection metadata and keyrings
are separate backup domains. This is not a whole-machine backup.

## Take a backup

Use the repository's `scripts/backup-collaboration` on the service host as root,
with `bash`, `util-linux`, coreutils and the server's PostgreSQL tools on PATH:

```sh
sudo install -d -m 700 /var/backups/commons
sudo ./scripts/backup-collaboration /var/backups/commons/community.dump
sudo sha256sum /var/backups/commons/community.dump
```

Choose a new archive name for each backup. The helper refuses to replace an existing
file, writes a private temporary file, checks its archive directory and publishes
it atomically with mode 0600. This is a logical snapshot, not continuous point-in-time
recovery. The checksum detects accidental transfer damage, not a malicious backup.
Only restore trusted archives: PostgreSQL dumps can contain executable SQL.

## Restore into a fresh host

1. Provision the matching NixOS module with networking disabled and without starting
   the collaboration service or invoking its CLI. Wait for PostgreSQL setup. Its
   `commons-collaboration` database must be empty. If it was initialized already,
   use another fresh target; the helper deliberately does not erase existing data.
2. Transfer the archive privately and verify its checksum. Have space in `/var/tmp`
   for the expanded SQL as well as space for PostgreSQL data, indexes and WAL.
3. Run the restore from a checkout of the matching revision:

```sh
sudo ./scripts/restore-collaboration /private/path/community.dump
```

The helper creates `/var/lib/commons-recovery/offline` and stops the collaboration
service. The NixOS unit checks this persistent maintenance marker before activation,
so neither D-Bus nor systemd can start it during recovery. It restores and quarantines in one database
transaction. Any SQL failure or schema mismatch rolls the entire transaction back.
A failed attempt leaves the service in maintenance mode. A successful attempt
also leaves it in maintenance mode, with all local human/bot bindings disabled and all restored invitations
and device sessions revoked. The helper does not change content, principal IDs,
node IDs, memberships or settings.

The maintenance marker survives reboot. Keep the configuration and external routing
isolated until reconciliation is complete. A skipped systemd condition can return
success from `systemctl start`; check `systemctl is-active` to determine whether the
service actually ran. Runtime masks alone do not override NixOS-generated units.

## Reconcile identities before admitting users

Inspect the disabled local bindings directly through PostgreSQL:

```sh
sudo -u commons-collaboration psql -X -d commons-collaboration -c \
  "SELECT id, kind, account, linux_uid, enabled FROM principals WHERE identity_mode='local' ORDER BY account"
getent passwd alice
id alice
```

A matching username or numeric UID alone is not proof that this is the same person.
Review the account owner, UID, supplementary `commons-members` group and the prior
membership inventory. Retired accounts and unknown owners must stay disabled.
Restoring a backup can also restore old memberships; reconcile any later revocations
from the independent inventory before pairing remote users or enabling local access.

Start the service locally to perform explicit administrative reconciliation:

```sh
sudo rm /var/lib/commons-recovery/offline
sudo systemctl start commons-collaboration.service
sudo commonsctl ready
sudo commonsctl node-identity
sudo commonsctl rebind-user PRINCIPAL_UUID alice EXPECTED_OLD_UID
```

`rebind-user` requires the disabled principal and its expected old UID. It preserves
the principal's history while binding it to the reviewed account's current UID,
and works for human and bot principals. Do not call `bind-user` to invent a new
identity for existing content. Unreviewed accounts remain disabled.

Old remote sessions and invites remain revoked, including ones that were valid at
backup time but revoked afterward. Pair a reviewed remote principal with a new
invitation using `commonsctl issue-invite --target-principal PRINCIPAL_UUID`.
Deliver the secret privately; do not paste it into logs, tickets or recorded demos.
The user removes the stale desktop connection and joins again. After verifying
identity, access and content, restore the original HTTPS address with a valid
certificate and take the old node out of service permanently.

## Verify and diagnose

- `systemctl status commons-collaboration postgresql postgresql-setup` checks lifecycle.
- `sudo commonsctl ready` checks the supported schema; `node-identity` must match the
  recorded source IDs, not a newly generated community.
- `journalctl -u commons-collaboration` exposes startup/configuration failures.
  Do not enable request/body logging to troubleshoot credentials or content.
- Verify one permitted read/write and one denied account, then reboot and repeat.
- Confirm a revoked device cannot regain access and users can pair afresh.
- Do not downgrade binaries against a migrated database. Rollback means restoring
  a matching backup with its matching release. Rehearse recovery before upgrades.

`make recovery-vm-test` restores a real archive into another VM, changes Alice's UID,
reuses her old UID for a different account, checks quarantine and explicit rebind,
reboots, refuses overwrite and rolls back an incompatible-schema archive. Existing
remote-identity/gateway tests establish authentication behavior; this recovery test
checks that restored credential records are all revoked. The restored device row
is a fixture record, not a claimed end-to-end desktop pairing test.
