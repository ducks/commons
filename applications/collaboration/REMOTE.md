# Remote identity foundation

Slice 011 adds remote human principals, invitations and device sessions. The
optional [HTTPS adapter](NETWORK.md) now exposes enrollment and authenticated
operations. The desktop supports saved HTTPS connections alongside local D-Bus; see
[the desktop guide](../desktop/README.md).

## Accounts and authorization

Schema 9 gives each principal an explicit identity mode: local, remote or system.
Local humans/bots retain account names, UIDs, NSS/group checks and historical
reservations. Remote humans have neither an account nor a UID. System principals
and local bots cannot enroll or pair as remote humans. Names do not link accounts.
Root-only RebindUser remains exclusively a local identity operation.

D-Bus resolves the caller's actual UID. The remote Rust entry point accepts a
session secret, never an author ID, UID or principal override. Both call the same
application operations, including read, write, settings, delivery and activity.
A RemoteClient is a handle, not proof of current authorization. Every operation
checks its session and enabled principal; conversation membership is checked by
the existing transaction logic. Old cursors and retry keys cannot restore access.

Principal/session share locks serialize in-flight operations with disable and
revocation. A revocation waits for an already-authorized transaction holding its
lock, then subsequent operations fail. Absolute expiry is rechecked after lock
waits before commit, so a blocked write cannot commit after its session expires.
Already delivered content cannot be recalled.

## Root administration

Find existing remote accounts and their retained device sessions before issuing
a replacement invitation or revoking a device:

```sh
commonsctl remote-members --limit 50
commonsctl remote-members --limit 50 --after PRINCIPAL_UUID
commonsctl device-sessions PRINCIPAL_UUID --limit 50
commonsctl device-sessions PRINCIPAL_UUID --limit 50 --after SESSION_UUID
```

Both commands return JSON with `items` and `next_after`. Use a nonempty
`next_after` as the next request's `--after`; empty means the end. Limits must be
between 1 and the configured `maxPageSize` (default 100). These are root-only
system D-Bus operations, not HTTP or desktop endpoints. They expose no secret
or credential hash. Local/system identities are excluded from `remote-members`.

Member entries include `principal_id`, `display_name`, and `enabled`, including
disabled members. Names are user-editable and not unique; verify the principal
ID against your administrative records rather than treating a name as identity
proof. Uncustomized profiles use the default display name `Member`.

Session entries include `session_id`, `device_label`, `expires_at_ms`, `revoked`,
`expired`, and `active`. Active means the member is enabled and the session is
neither revoked nor expired at query time. It does not mean the device is online.
Labels are user-supplied and not proof of device ownership. There is no last-seen
tracking. Expired/revoked records may be pruned by subsequent enrollment; this
inventory is current retained state, not a permanent audit log.

Pagination is by canonical UUID, not creation time. Each page sees current state;
there is no snapshot across pages. A concurrent insertion before the boundary
requires a fresh scan. A missing or non-remote principal in `device-sessions` is
an error; an existing remote member with no retained sessions returns an empty page.

Create a new-member invitation, granting only the selected scopes:

```sh
umask 077
commonsctl issue-invite --scope CHANNEL_UUID --scope SPACE_UUID > invite.json
```

The default role is member; `--role moderator` is explicit. Owner grants, duplicate
scopes and oversized grants are rejected. With no scopes the new member joins
with no existing content access. The returned JSON includes the node/community
IDs, invitation ID, one-time secret and expiry. Treat the entire response as a
credential. It is printed once for deliberate distribution, never logged by the
service. Do not put it in source control, terminal transcripts or public URLs.

To pair another device with an existing remote human:

```sh
commonsctl issue-invite --target-principal PRINCIPAL_UUID > pairing.json
```

Pairing cannot add grants or target local/system/bot/disabled identities. The
network adapter delivers redemption over TLS; there is intentionally no
CLI argument that accepts bearer secrets or remote operations over local D-Bus.

For an expired/lost device, find the member with `remote-members`, inspect
`device-sessions`, revoke the old session if it is still active, then issue a
pairing invitation with that member's `principal_id`. This preserves the account,
membership and content. A new-member invitation would create a separate account.

```sh
commonsctl invite-status INVITE_UUID
commonsctl revoke-invite INVITE_UUID
commonsctl revoke-session SESSION_UUID
commonsctl disable-user PRINCIPAL_UUID
```

Invite status is root-only and never returns a secret. It reports the principal
and session created by a consumed invite, allowing recovery when a redemption
response was lost: revoke that session and issue a pairing invite for that same
principal. A consumed invite never produces a second account. Expired records
are pruned when new invitations are issued, so keep administrative identity
records if recovery is needed after the invitation retention period.

Disabling a principal atomically revokes its sessions and pending pairing
invites and removes activity. Re-enabling a remote identity is not implemented;
RebindUser cannot be used to turn one into a Linux-bound account. A remote client
may revoke its own session through the Rust API. Root revocation is by session ID.

## Credentials and limits

Secrets contain 32 bytes from the Linux random source, encoded as 64 lowercase
hex characters. Only SHA-256 digests are persisted; credential-bearing Rust DTOs
do not implement Debug. Neither table queries nor errors echo bearer secrets.
Enrollment validates the intended node/community, consumes the invitation,
creates a human or pairs an existing one, applies grants and issues a session
in one transaction. Failed validation/capacity/expiry leaves the invite unused.

NixOS options under services.commons.collaboration, with matching daemon flags:

| Option | Default | Allowed range |
|---|---:|---:|
| inviteTtlSeconds | 86400 | 1-2592000 |
| sessionTtlSeconds | 2592000 | 1-31536000 |
| maxInvites | 1000 | 1-100000 |
| maxSessionsPerPrincipal | 10 | 1-1000 |
| maxInviteGrants | 20 | 0-1000 |

Session lifetimes are absolute, not extended by activity. maxInvites includes
consumed/revoked records until expiry to bound storage while retaining recovery
information. Enrollment removes expired/revoked session records before enforcing
per-principal capacity. Lowered limits reject new issuance; they do not silently
revoke existing devices. These are administrative resource limits, not network
rate limiting; request/rate limits belong to slice 012.

Presence/typing uses separate leases per remote session and channel. Readers see
one aggregate entry per principal: presence lasts while any valid device lease
exists; typing is true while any valid device is typing. Session revocation or
one device leaving does not remove another valid device's lease. Local processes
with the same UID continue sharing one lease. maxActivityEntries now bounds
device/channel leases. Activity retains only session digests, not bearer secrets.

## Validation and upgrade

Run `make remote-identity-vm-test` for real PostgreSQL enrollment races, retries,
private-content denial, forum/settings integration, pairing limits, activity,
revocation, expiry during an actual row-lock wait, and service reconnection.
The VM explicitly runs the database test ignored by ordinary `cargo test`.
Root-only D-Bus administration is also checked there. `make collaboration-vm-test`
retains the local identity/content regressions and transactional upgrade checks.

Schema 8 upgrades transactionally to 9, retaining node IDs and existing bindings.
Older service binaries reject schema 9. Roll back only with a matching database
backup. Desktop connection UI and federation are not provided by the identity layer.
