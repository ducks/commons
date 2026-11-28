# Messages, API version 1

Channels and forum topics share one message implementation. The service assigns
identity, author, position, timestamps and revision. Clients provide content,
a conversation ID, an optional reply target and a retry key. No client-supplied
author or generic message-kind field exists.

## Types and provenance

The Rust client crate exposes MessageBase composed into UserMessage, BotMessage
and SystemMessage. On D-Bus, MessageEnvelope contains base, kind, payload_version
and payload_json. Decode it with MessageEnvelope::decode. Unknown kinds,
versions or malformed payloads produce Unsupported; hidden messages produce
Tombstone. Neither fallback exposes an opaque body. Server reads sanitize those
bodies too. Preserve the base ID and position when displaying a placeholder.

Version-one payloads:
- user: TextContent { text }.
- bot: BotContent { text, invocation_id }, with an empty invocation ID for none.
- system: SystemEvent tagged by event, currently message_hidden with message_id
  and actor_id. This is structured data, not stored display prose.

Root provisions a bot with commonsctl bind-bot ACCOUNT. The account must belong
to commons-members and be dedicated to that bot. BindUser cannot convert a bot
into a human or BindBot convert a human into a bot. DisableUser and RebindUser
also manage bot bindings while preserving kind and historical reservations.
GetCurrentUser and conversation-management operations remain human-only.
An administrator supplies the bot with its conversation IDs; bots can fetch,
list, send and edit messages in scopes where they have member access. Bots
cannot hold owner/moderator roles or manage membership.

SendUserMessage requires a human principal; SendBotMessage requires a bot.
System authors have no Linux account/UID binding. There is no SendSystemMessage
operation: hiding content inserts a system event in the same transaction.
System events cannot be edited or hidden through these methods.

## Operations

All methods use org.commons.Collaboration1 on the existing system bus endpoint.
The Rust types define exact D-Bus field order.

| Method | Input | Result |
|---|---|---|
| BindBot | account string, root only | CurrentUser binding |
| SendUserMessage | SendMessage | MessageEnvelope |
| SendBotMessage | SendBotMessage | MessageEnvelope |
| GetMessage | message ID | MessageEnvelope |
| ListMessages | MessageQuery | MessagePage |
| EditMessage | EditMessage | MessageEnvelope |
| HideMessage | message ID, expected revision u64 | MessageEnvelope |
| MessageHistory | message ID, cursor, limit u32 | MessagePage |

SendMessage fields: conversation_id, request_key, text, reply_to, all strings.
SendBotMessage fields: message (SendMessage), invocation_id (string).
MessageQuery fields: conversation_id, cursor (strings), limit (u32).
EditMessage fields: message_id (string), expected_revision (u64), text (string).
MessagePage fields: items (array of envelopes), next_cursor (string).
MessageBase fields: id, conversation_id, author_id (strings), position and
revision (u64), reply_to (string), created_at_ms and updated_at_ms (u64),
hidden (boolean). Timestamps are Unix milliseconds, not ordering tokens.

Text is nonblank UTF-8 without NUL, preserved as supplied. The byte limit defaults
to 65536, configurable with services.commons.collaboration.maxMessageBytes
(1-1048576), or --max-message-bytes on the service. Limits count UTF-8 bytes,
not characters. The optional reply ID is empty for none; otherwise it must
identify a message in the same conversation. Invocation IDs and retry keys
must parse as UUIDs. Identifiers are opaque and case-sensitive on the wire.

Payloads are source text, not trusted HTML. No Markdown rendering happens in
this slice. Desktop clients must escape text, sanitize any future Markdown HTML,
and validate links before opening them. A typed payload is not an HTML safety
boundary. CLI output is JSON with escaped control characters.

## Ordering, retries and edits

Positions increase within each conversation and never change after creation.
The service locks the scope and allocates positions transactionally. Concurrent
calls commit distinct positions, regardless of client clocks. Edits and hides
retain the original position. Each hide adds a new positioned system event.

A request key belongs to the authenticated principal across all conversations.
Persist the key before sending and reuse it only for that exact request.
Same-key identical sends return the original message ID and its CURRENT view;
an intervening edit or hide is reflected. Different content, conversation,
reply, invocation or send kind conflicts. Different principals may reuse keys.
Requests store a hash and message reference, not a historical response body.
Keys survive daemon restarts and reboot. No expiry/pruning policy exists yet.

Only authors may edit their user/bot messages. Authors, owners and moderators
may hide them. Every mutation checks the expected current revision, returning
Conflict on a stale revision or an already hidden message. Edits preserve bot
invocation provenance. No unhide operation exists.

History exposes immutable revisions only while the current message is visible
and the caller remains a member. Hiding blocks all history through this API,
including for authors and moderators. Retained bodies still exist in PostgreSQL
and backups; hide is not secure erasure. A future moderation audit interface
would need a separate authorization policy. Previously delivered client data
cannot be recalled.

## Pagination and authorization

Lists order by position and history by revision, bounded by maxPageSize.
The same signed five-minute, restart-invalidated cursor scheme as conversations
binds caller, resource, list/history operation and limit. Every page rechecks
current identity and membership. Cursors confer no access. Pages are live views,
not snapshots; clients deduplicate by message ID/revision and refresh as needed.

Scope locks are acquired before reading current membership or message bodies.
This prevents a request that waits for revocation/hiding from using a stale
snapshot. Unknown and inaccessible resources return the same AccessDenied.
InvalidInput, InvalidCursor, Conflict and Unavailable use the existing typed
error namespace. Delivery uses reference-only journal entries and periodic empty wakeups; see
DELIVERY.md.

## CLI example

```sh
commonsctl send CONVERSATION_ID 'Hello' --request-key REQUEST_UUID
commonsctl send CONVERSATION_ID 'Reply' --reply-to MESSAGE_ID --request-key NEW_UUID
commonsctl messages CONVERSATION_ID --limit 20
commonsctl message MESSAGE_ID
commonsctl edit MESSAGE_ID 1 'Updated'
commonsctl history MESSAGE_ID --limit 20
commonsctl hide MESSAGE_ID 2
# Run as the bound bot account:
commonsctl send CONVERSATION_ID 'Automated result' --bot --request-key BOT_REQUEST_UUID
```

## Storage and checks

Schema 3 transactionally upgrades schemas 1/2, preserving identities and
conversation scopes. It adds the internal system principal, nullable credentials
only for system principals, conversation counters, messages, revisions and retry
records. A failed migration leaves the previous schema intact. Older binaries
cannot read schema 3; use a matching backup for rollback.

make collaboration-vm-test exercises real PostgreSQL, system D-Bus identities,
user/bot/system variants in both conversation kinds, concurrent processes,
idempotency, revision conflicts, moderator attribution, payload size boundaries,
reply boundaries, private reads/history, revocation, forced hide/lock races,
failed schema upgrades and persistence. API unit tests cover unsupported payload
fallbacks. Durable event delivery and read positions are documented in DELIVERY.md.
CHAT.md describes channel workflows. FORUM.md describes atomic topic opening and moderation. The [native client](../desktop/README.md) provides shared graphical rendering. The service still uses one serialized database connection.
