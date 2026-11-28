# Chat workflows, API version 1

Chat channels use the existing conversations, messages, revision history, durable
change feed and read positions. No separate chat-message table or delivery system
exists. Channel creation/membership use CreateChannel and SetMember; history,
replies, editing, hiding and reconnect use the shared APIs in MESSAGES.md and
DELIVERY.md. User/bot/system provenance rules remain unchanged.

## Composition and explicit mentions

SendChatMessage accepts a typed struct with fields in this order:
message (SendMessage), mentions (array of principal ID strings), as_bot (boolean),
invocation_id (string, empty for none). It requires a channel and calls the shared
send implementation. as_bot selects the authenticated bot operation; it cannot
turn a human into a bot. A human cannot supply invocation metadata.

Mentions are explicit principal IDs, not parsed handles or arbitrary text. Every
target must be an enabled human/bot principal with membership in that channel.
Unknown, disabled and inaccessible targets all return the same InvalidInput.
The input array has a configurable maximum, checked before normalization. IDs
are sorted/deduplicated; their order does not affect idempotency. Self-mentions
are allowed but do not add unread counts. Plain @name text has no mention effect.

Mention rows, the message, ordering counter, journal and retry record commit in
one transaction. Recipient IDs participate in the request fingerprint. Reusing
a key with different recipients conflicts. Keep using the same send method when
retrying: SendChatMessage and the older send operations have distinct request
fingerprints even when mentions is empty. Legacy retry fingerprints are preserved.

GetMessageMentions(message ID) returns sorted explicit recipient IDs to a current
member, or an empty array for a tombstone. No body/history is returned. Existing
recipient metadata is immutable: editing source text preserves the selected
recipients and does not create a new unread position. Editing mention recipients
is not implemented. Hidden content contributes neither unread nor mention counts.
The original maximum is 100 recipients, so retrieval is bounded even after an
administrator reduces the configured send limit. This is metadata for the local
client; there are no push/email notifications or mention parsing rules yet.

## Channel summaries

ListChatSummaries(cursor string, limit u32) returns ChatSummaryPage:
items (array of ChatSummary), next_cursor (string). Each summary contains:
- channel: the existing Conversation struct, including title and caller role.
- last_position and read_position: u64 values in the shared message ordering.
- unread_count (u32) and unread_capped (boolean).
- mention_count (u32) and mentions_capped (boolean).

Only currently accessible channels appear. Topics are excluded. Humans and bots
can list their own channel summaries. Counts include visible user/bot messages
after the caller's read position, excluding their own messages and system events.
The mention count is the subset explicitly addressed to that principal. Edits
do not reset read progress. Hidden positions and system events still participate
in last_position; MarkRead can advance through them normally.

Counts stop at the configured cap plus one matching row. A capped count means
"more than this many", not an exact total. SQL may scan additional nonmatching
rows; this is not a fixed database-work or throughput guarantee. Existing message
positions and a partial unread index support these queries.

Pages follow channel ID order with the existing caller/filter/limit-bound signed
five-minute cursors, invalidated by restart. Authorization is rechecked after
scope locks. A concurrently revoked candidate may be omitted; if next_cursor is
nonempty, continue even when the returned items array is empty. Pages are live
views, not snapshots. Durable change references tell clients when to refresh
summaries; read_changed affects only the authenticated principal's own stream.

## Ephemeral presence and typing

SetPresence(channel ID, present boolean) and SetTyping(channel ID, typing boolean)
return no body. GetChannelActivity(channel ID, cursor, limit) returns ActivityPage
with items and next_cursor. ChannelActivity fields are principal_id, kind
(human/bot), typing (boolean), expires_in_ms (u64, remaining presence lifetime).

Activity requires current channel membership and an eligible authenticated
principal. There is no caller-supplied actor ID. Reads recheck participant
membership, enabled identity, current NSS account and Linux group eligibility.
No activity data is sent in broadcast signals or recorded in durable journals.
Clients may refresh activity on the existing empty heartbeat or their own timer.
Forum topics do not expose typing/presence through these methods.

Each principal/channel pair has one lease shared by that principal's clients.
SetPresence(true) refreshes its presence deadline; SetTyping(true) refreshes
presence and starts the shorter typing lease. Presence refresh alone does not
extend typing. SetTyping(false) clears typing without extending presence;
SetPresence(false) removes the lease entirely. Multiple clients share this state,
so a stop from one client affects the same principal's lease in other clients.

Deadlines use the daemon's monotonic clock. Clients heartbeat while active and
stop refreshing when idle/disconnected. An unclean disconnect expires without a
cleanup request; presence is a recent-heartbeat hint, not proof of an open
connection. Restart/reboot clears all leases. Expired entries are lazily pruned
before activity operations, with a strict global entry cap bounding memory even
while idle. New leases at capacity return CapacityExceeded; existing ones can
refresh, and offline/expiry releases capacity. There is no waiting client queue.

SetMember removal and DisableUser immediately discard matching leases. Regranting
access or rebinding does not restore them. External NSS/group changes are checked
when activity is read; invalid participants are omitted and their scanned leases
removed. An account recreated with identical UID/name still needs the documented
identity deprovisioning workflow. These hints are not an authentication mechanism.

Activity pages use principal-ID ordering and the existing signed cursor scheme,
bound to caller and channel. Expiry, revocation and refresh make pages live views;
clients deduplicate IDs and refresh from the beginning when needed. Payload-free
wakeups reveal no presence IDs, typing state or private channel activity.

## Limits and operations

Additional services.commons.collaboration options (service flags use kebab case):

| Option | Default | Range |
|---|---|---|
| maxMentions | 20 | 0-100; zero disables explicit recipients |
| maxSummaryCount | 1000 | 1-1000000 |
| maxActivityEntries | 10000 | 1-100000 global principal/channel leases |
| presenceTtlSeconds | 60 | 1-3600 |
| typingTtlSeconds | 5 | 1-60, no greater than presence TTL |
| activityEnabled | true | false adds --disable-activity |

Activity can be disabled independently of durable chat. Authorized activity calls
then return Unavailable; messages, mentions, summaries and catch-up still work.
All list responses also honor maxPageSize. Existing message size and event
retention limits still apply. Rate-based send throttling remains later work;
this slice bounds state and response sizes. The native client is documented in
[the desktop guide](../desktop/README.md).

```sh
commonsctl create-channel General
commonsctl set-member CHANNEL_ID OTHER_PRINCIPAL_ID member
commonsctl chat-send CHANNEL_ID 'Please review' --mention OTHER_PRINCIPAL_ID --request-key UUID
commonsctl chat-send CHANNEL_ID 'Reply' --reply-to MESSAGE_ID --request-key ANOTHER_UUID
commonsctl messages CHANNEL_ID --limit 20
commonsctl chats --limit 20
commonsctl mentions MESSAGE_ID
commonsctl mark-read CHANNEL_ID POSITION
commonsctl presence CHANNEL_ID true
commonsctl typing CHANNEL_ID true
commonsctl activity CHANNEL_ID --limit 20
commonsctl typing CHANNEL_ID false
commonsctl presence CHANNEL_ID false
```

Schema 5 adds message_mentions and indexes; schemas 1-4 upgrade transactionally.
Existing text is not scanned/backfilled for mentions. Presence has no database
schema or backup state. Restore/downgrade requires compatible content and schema.

make collaboration-vm-test exercises actual Linux principals, PostgreSQL and
D-Bus: human/bot chat exchange and reconnect, shared history/tombstones, explicit
mentions and atomic rollback, capped unread summaries and read progress, private
activity, capacity, typing expiry, killed-client expiry, revocation/disable/group
changes, a forced revoke/typing lock race, disabling activity, schema rollback,
restart and reboot persistence. The native client now consumes these operations.
