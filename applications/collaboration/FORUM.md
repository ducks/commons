# Forum workflows, API version 1

Forum spaces own membership; their topics inherit it. Topics use the same message
table, positions, author bindings, retry records, revisions, tombstones and durable
change feed as channels. There is no separate forum-post backend.

## Atomic creation and replies

OpenTopic accepts space_id, title, text and request_key (all strings), returning
OpenedTopic { topic: ForumTopic, opening: MessageEnvelope }. Any enabled eligible
human member may create one. Topic metadata, the first user message at position 1,
its revision, change references and request record commit in one transaction.
A failed opening write leaves no topic or event behind.

Titles use the existing trimmed 1-200 UTF-8 byte rules without control characters;
opening text uses the configured message byte limit and shared text validation.
A new topic receives its ID on the server. Bot principals may reply to topics but
cannot create them or perform topic moderation through these methods.

Creation keys share the principal-wide retry namespace with message sends. Repeat
the same OpenTopic request after a timeout/disconnect; it returns the original
IDs with CURRENT authorized topic metadata and opening-message view. Title
whitespace is normalized before fingerprinting; source text is preserved. Changed
request content or reuse in a different operation conflicts. Retrying after an
opening has been hidden returns a tombstone, never the original body. Current
space access is required even for a retry.

The old CreateTopic operation remains a metadata-only compatibility primitive.
Use OpenTopic for the forum workflow. Existing topics are preserved, including
ones without an opening; no synthetic body is created during migration. The
atomic-opening guarantee belongs to OpenTopic, not the legacy operation.

Replies use SendUserMessage/SendBotMessage and the existing CLI send command.
Optional reply_to references must identify a message in the same topic. Fetch
history with ListMessages and follow references with GetMessage. Shared pagination,
expected message revisions, hiding and reconnect behavior remain unchanged.

## Topic state and moderation

GetTopic(topic ID) returns ForumTopic:
- conversation: the existing Conversation struct, including current caller role.
- closed: boolean, whether new replies are blocked.
- revision: u64 topic-metadata revision, starting at 1.
- first_message_id: string, empty for a legacy topic with no messages.
- last_position: u64, including system messages and hidden positions.

Metadata revision is independent of message revision and position. A reply or
body edit does not invalidate a pending topic-title/state edit. Both ordinary
members and bots may read allowed forum topics and lists.

SetTopicClosed(topic ID, expected_revision u64, closed boolean) and
RenameTopic(topic ID, expected_revision u64, title string) require the space owner
or a moderator. Creating a topic does not itself grant moderation rights. Stale
metadata revisions return Conflict with the current revision after authorization.
A request that already matches current state/title with the correct revision is a
no-op, with no new event or revision. A stale revision still conflicts even when
the requested state matches; fetch current state to reconcile.

Closing blocks ALL new user/bot sends, including those from owners/moderators.
Reopen explicitly before replying. The closed check is in the shared send path,
after scope locking and before allocating a position, so older send APIs cannot
bypass it and a waiting writer observes a committed closure. Already accepted
send retries still return the message's current view. Closed topics remain
readable; authorized body edits and hiding remain available.

Each actual state/title change increments topic revision and inserts a system
message in the same transaction. Version-one SystemEvent adds:
- topic_state_changed: topic_id, actor_id, closed.
- topic_renamed: topic_id, actor_id, title.

The system principal is the message author; actor_id comes from the authenticated
moderator. These events are immutable and cannot be sent by clients. Older typed
clients safely render unsupported events as placeholders. Change journals contain
references only, not the event's private title/body. Clients refresh topic metadata
on conversation_changed and the message timeline on message_changed.

Existing HideMessage permissions apply: authors can hide their own user/bot content;
space owners/moderators can hide others' content. Hiding creates an attributed
system event and blocks normal history access to the hidden body. There is no
whole-topic hiding/deletion, unhide, ownership transfer or moderation audit API.

## Listing and navigation

ListTopics accepts ForumTopicQuery { space_id, state, cursor, limit }, with strings
followed by limit u32. state is empty/all, open or closed. ForumTopicPage contains
items and next_cursor. The caller must currently belong to the requested space.

Lists use ID ordering with the existing caller/space/filter/limit-bound signed
five-minute cursors, invalidated by restart. maxPageSize bounds each response.
Pages are live views, not snapshots; refresh or process change references when
topics enter/leave a state filter. There are no private totals. Unknown and
inaccessible topics return the same AccessDenied. Listing a channel as a space
is denied. State transitions cannot alter channel metadata.

Topic messages remain ordered by their stable positions and use the existing
ListMessages cursor. A tombstone retains its position, and system events occupy
new positions. Opening-message identity does not change when hidden or edited.
No threaded rendering, activity-ranked topic ordering or arbitrary position seek
is introduced in this slice.

## CLI workflow

```sh
commonsctl create-space Engineering
commonsctl set-member SPACE_ID OTHER_PRINCIPAL_ID member
commonsctl open-topic SPACE_ID 'Design review' 'Opening discussion' --request-key UUID
commonsctl topics SPACE_ID --state open --limit 20
commonsctl topic TOPIC_ID
commonsctl send TOPIC_ID 'A reply' --reply-to OPENING_ID --request-key ANOTHER_UUID
commonsctl messages TOPIC_ID --limit 20
# As the space owner or moderator:
commonsctl rename-topic TOPIC_ID 1 'Revised title'
commonsctl close-topic TOPIC_ID 2
commonsctl reopen-topic TOPIC_ID 3
```

New closed-send errors use org.commons.Collaboration.Error.TopicClosed. This is
returned only after current access is verified. Clients should refresh state on
TopicClosed or Conflict, rather than silently retrying with different keys.

## Storage and validation

Schema 6 adds closed and topic_revision to conversations, with a constraint
preventing state changes on channels. Existing topic messages, IDs, positions and
memberships remain intact. Schemas 1-5 upgrade transactionally; a partial migration
rolls back. A matching database backup is required for an older binary rollback.
No new daemon, configuration knob or independent storage backend is needed.

make collaboration-vm-test covers a seeded schema-5 topic upgrade and partial
migration rollback, two-user and bot replies through shared APIs, atomic opening
failure, concurrent retry deduplication and competing metadata edits, private
list/cursor checks, role enforcement, attributed close/reopen/rename/hide events,
rollback if system-event insertion fails, a forced close/send lock race, hidden
opening retries, access loss, restart and reboot. The native client is described in [the desktop guide](../desktop/README.md).
