# Durable delivery and read state, API version 1

Messages, conversation creation and membership changes commit references into a
per-principal journal in the same PostgreSQL transaction as the mutation. Read
progress writes a reference only to that principal's journal. Failed journal
writes roll back the domain mutation, message counter and retry record too.

This is an invalidation feed, not an archive of message bodies. Each event has
sequence (u64), kind, scope_id, conversation_id and message_id (strings). Empty
IDs mean that field does not apply. Sequences belong to one principal's stream;
they are distinct from message positions and reveal no other stream's activity.

| Kind | Client action |
|---|---|
| scope_changed | Refresh the authorized scope and its conversations; also emitted on grants/role changes |
| conversation_changed | Refresh conversation metadata |
| message_changed | Fetch the current message by ID and upsert by ID/revision |
| access_lost | Clear all cached conversations/messages/read state belonging to scope_id |
| read_changed | Refresh this principal's read position for conversation_id |

A hide emits references to the tombstoned message and its new system message,
not the historical body. Retrying an identical send emits no duplicate event.
FetchChanges rechecks the caller and current scope membership. After revocation,
previous message references from that scope are suppressed. An access_lost marker
is still delivered only to the former member, containing the scope it already
had access to, never new private conversation/message IDs. Rejoining produces a
scope_changed marker, so a client rebuilds that scope after clearing it.

Events identify affected state; they do not authorize reads. Recheck resource
access through normal methods. Previously received data cannot be recalled.
On AccessDenied for the feed itself, clear all cached collaboration state and
require identity/access recovery before resuming. Disable/rebind and NSS/group
eligibility are checked on every call, including existing D-Bus connections.

## Sync protocol

All methods belong to org.commons.Collaboration1:

| Method | Input | Result |
|---|---|---|
| BeginSync | none | durable cursor string at the caller's current head |
| FetchChanges | cursor string, limit u32 | ChangePage { items, cursor, has_more } |
| GetReadPosition | conversation ID | ReadPosition { conversation_id, position } |
| MarkRead | conversation ID, position u64 | ReadPosition |
| ChangesAvailable | signal, no arguments | payload-free periodic wakeup |

For initial sync or ResyncRequired:
1. Call BeginSync and save its cursor before rebuilding.
2. Clear local cached state. Page through currently authorized resources and
   messages using the existing APIs. Treat inaccessible resources as removed.
3. FetchChanges from the saved cursor and reconcile references against current
   authorized state until has_more is false.
4. Persist the new cursor only after applying the page successfully. Continue
   fetching on wakeups, reconnect, or a polling timer.

Changes during the rebuild appear after the starting cursor. If retention runs
out during a rebuild, discard that attempt and start again. BeginSync does not
return a snapshot or clear server state. Older schema-3 content is loaded by the
initial resource listing; there is no synthetic historical event backfill.

Delivery is at least once. Replaying a page is valid: upsert messages by stable
ID/current revision, never append once per event. Access-loss markers are
idempotent. Unknown event kinds require a full resync rather than silently
advancing past changes the client cannot interpret. No graphical client exists
yet; the integration test exercises this reconciliation through actual APIs.

Cursor MACs are bound to the principal and use a key stored with the database.
They survive daemon restart and reboot, and are independent of fetch batch size.
They are encoded, not encrypted, and contain only the caller's own sequence.
Do not edit them. Invalid/tampered/cross-principal cursors yield InvalidCursor;
an empty cursor or one before the retained floor yields ResyncRequired. Database
restore can invalidate a newer cursor; the client must resync on InvalidCursor
as well. Losing the signing key requires clients to resync.

Each call examines at most limit journal entries, then filters current access.
An empty page can have has_more=true; advance its cursor and keep fetching.
Do not use items.length to decide whether catch-up is complete. A cursor at the
head remains valid while idle. It is event retention, not wall-clock age, that
expires a delivery cursor. Existing resource pagination cursors still expire
after five minutes and on daemon restart.

## Wakeups and failures

ChangesAvailable is an empty periodic broadcast independent of mutation activity.
It contains no titles, bodies, resource IDs, event counts or recipient IDs.
There is no subscriber registry or per-client buffer in the daemon. Ordinary
nonmembers may observe the heartbeat, which reveals service availability but
not whether private content changed. Clients must filter the service's bus name,
interface and object path; a signal is only a hint to fetch, never authority.

The first wakeup occurs after the configured interval; missed ticks are skipped.
A crash after commit and before a wakeup does not lose the journal entry.
Clients fetch on reconnect even without a signal. Signal failure exits the
service so systemd can recover. Periodic wakeups trade latency/idle traffic for
simple bounded state. Zero disables wakeups for clients that poll explicitly.

## Read state

Read positions are monotonic per authenticated principal and conversation. A
smaller/equal mark returns the existing value without creating an event. Values
beyond the current conversation head are rejected, including oversized u64s.
Zero is the initial unread position. A mark indicates the caller's chosen
position, not proof that a human actually read every message. Hidden positions
remain valid, and system messages participate in the same ordering.

Read-state access requires current membership. One user's mark never changes
another's state or journal. Progress survives restart, reboot and temporary
membership removal, but is unavailable until access is granted again. Bot
principals may use their own read state; humans cannot supply a different actor.

## Configuration, storage and limits

Under services.commons.collaboration:
- maxEventBatch: 1-1000, default 100, maximum examined entries per fetch.
- retainedEvents: 1-1000000, default 10000, references retained per principal.
- wakeupIntervalSeconds: 0-3600, default 5, zero disables signals.

CLI service equivalents are --max-event-batch, --retained-events and
--wakeup-interval-seconds. Batch size is separate from resource maxPageSize.
A small retention window may require frequent resync under load; increasing it
never restores events already removed. Startup applies a reduced retention cap
before serving requests; each append prunes the affected streams transactionally.

Fan-out uses SQL rather than loading member lists into the daemon. Storage is
bounded per principal, not globally: writes and disk scale with membership and
principal count. No internet-scale throughput claim is made. The daemon still
serializes operations on one PostgreSQL connection. Direct database mutation is
not a supported API: domain writers must call commons_emit in the same transaction.
All scope permission checks use fresh statements after acquiring scope locks.

Schema 4 adds delivery configuration/key, streams, references and read positions.
Upgrades from schemas 1-3 are transactional. Back up these tables together with
content and identity state. Restoring an older backup can require client resync;
older binaries require a matching backup rather than a direct schema downgrade.

```sh
commonsctl begin-sync
commonsctl changes CURSOR --limit 20
commonsctl read-position CONVERSATION_ID
commonsctl mark-read CONVERSATION_ID 42
```

make collaboration-vm-test covers failed migration rollback, atomic event failure,
reference-only replay, client reconciliation, current authorization after a forced
lock wait, membership loss/rejoin, cursor misuse/retention, bounded batches,
per-user monotonic read state, an unauthorized signal listener, SIGKILL after
commit before the first wakeup, restart and reboot. CHAT.md describes channel summaries and presence/typing. FORUM.md describes topic workflows. The [native client](../desktop/README.md) now consumes these operations.

Schema 7 also supports private `settings_changed` references, with empty scope,
conversation and message IDs. Only the caller receives them, regardless of scope
membership. See [SETTINGS.md](SETTINGS.md) for refresh and notification behavior.
