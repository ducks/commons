# Profiles and settings

Schema 7 adds private, persistent settings to the existing authenticated principal.
Human and bot callers can edit their own settings. System principals cannot log in.
Settings never change principal IDs, Linux bindings, roles or group membership.

```sh
commonsctl settings
commonsctl settings-options
commonsctl set-profile 1 'My display name' diamond
commonsctl set-preferences 2 America/New_York dark mentions
commonsctl profile PRINCIPAL_UUID
commonsctl conversation-preferences CONVERSATION_UUID
commonsctl set-muted CONVERSATION_UUID 1 true
commonsctl notifications CONVERSATION_UUID
commonsctl should-notify MESSAGE_UUID
commonsctl format-timestamp 1719835200000
```

Use returned revisions, not the example revisions, for subsequent writes.
Profile and global preferences share one revision; conversation mute has its own
revision per user/conversation. Stale writes return Conflict, even for an otherwise
unchanged value. Accepted no-ops do not increment revisions or emit events.

## Public profile, private preferences

Public profiles contain only principal ID, trusted kind, display name and built-in
avatar. Another user's profile is readable only with a shared scope or when they
authored a message in a currently accessible conversation. Historical authors
remain identifiable after leaving or being disabled. The relationship and caller's
membership are checked after locking the scope, including after lock waits.

Display names are trimmed, 1-80 UTF-8 bytes, without control characters. They are
not unique or trusted provenance: a human named System is still kind human.
Avatars are circle, square, triangle or diamond, with no uploaded/external URLs.
Default names are Member, Bot or System, never Linux account names. Clients must
render names as text, not markup. Other users cannot fetch private preferences.

Defaults are UTC, system theme, all notifications, and unmuted. Named timezones
must exist in PostgreSQL's installed timezone database; aliases in that database
are accepted. FormatTimestamp takes epoch milliseconds and returns local wall
time (second precision), timezone and UTC offset, including DST. Theme choices
are system/light/dark. The [desktop client](../desktop/README.md) applies the saved
preference; the service itself owns persistence and validation, not GUI rendering.

The authenticated `FindTimezones(search)` D-Bus method and HTTPS `timezones`
operation search this installed catalog. Search is a case-insensitive literal
substring, at most 100 UTF-8 bytes without control characters. Results are sorted
by name with C collation and limited to 50; an empty search returns the first 50.
Refine the search when the result is full. This is additive: the existing settings
options tuple and save validation stay compatible.

## Notification policy

NotificationSummary works for channels and topics. Unread and explicit-mention
counts use the same bounded query as chat, capped by maxSummaryCount with
separate capped flags. Attention count is unread for all, explicit mentions for
mentions, and zero for none or a muted conversation. Muting or changing policy
never marks messages read, changes membership, or suppresses durable delivery.

ShouldNotify returns a decision for one currently accessible message:

- Hidden, own, system, unsupported and already-read messages do not notify.
- Muted conversations and none do not notify.
- Mentions requires an explicit mention; all accepts other unread user/bot messages.

This is a current-policy decision, not an outbound notification service or a
persistent notification inbox. Clients consume message_changed references, fetch
the authorized message and decision, and deduplicate notices by message ID.
Catch-up can include edits as well as new messages. Clients should establish their
own startup/foreground policy rather than toast every message in initial history.

Explicit mention composition currently belongs to chat. A forum reply, reply
reference or literal @name does not implicitly mention anyone. Forum users can
choose all or mute; mentions alone currently produces no forum attention.

## Change delivery and persistence

Profile, preference and mute mutations emit a private settings_changed reference
in the same transaction. Only the caller's stream advances. Its scope,
conversation and message IDs are empty; consumers refresh their own settings and
visible conversation preferences. This works even without scope membership.
No private preference values or muted conversation IDs are broadcast.

Public profile changes are fetched on demand; this slice does not fan out profile
invalidation to other users. Clients should refresh profiles when loading views.
Defaults initialize lazily without emitting changes. Stored preferences and mute
survive restart, reboot and membership removal/regrant. Access checks still deny
conversation preference reads and writes while membership is absent.

Upgrade from schema 6 is transactional and preserves existing identities, content,
read state and delivery cursors. Older binaries need a matching database backup.

## Validation

Timezone names are copied from PostgreSQL's installed catalog into a temporary
table on the service's database connection before it publishes D-Bus or HTTP
access. Search and preference validation use that snapshot, avoiding repeated
catalog enumeration while interactive requests wait for the shared connection.
This adds no persistent schema or backup data. Restart the service if the database
server's timezone catalog changes in place. Authorization still runs for every
request, and search retains its literal matching, ordering and 50-result limit.

`make collaboration-vm-test` runs real multi-user system D-Bus and PostgreSQL
checks: schema upgrade rollback, malformed identity fields, scoped profile reads,
revision conflicts, private delivery, invalid choices, timezone/DST formatting,
all/mentions/none with mute, content/read-state independence, write/event rollback,
revocation, restart and reboot persistence. No mocked database or bus substitutes.
