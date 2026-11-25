# Conversations and access, API version 1

The system-bus name and object path are unchanged. The Rust client bindings
are in commons-collaboration-api. All new methods resolve the authenticated
caller; there is no request field for an acting user or author.

These methods create conversation metadata. Shared messages are documented in
[MESSAGES.md](MESSAGES.md). DELIVERY.md covers catch-up; FORUM.md adds atomic topic opening and moderation.
A graphical interface remains a later slice.

## Resources and roles

A channel has its own access scope. A forum space owns a scope inherited by
every topic in that space. Topics cannot have membership overrides. Scope and
conversation IDs are UUID strings; clients must treat them as opaque.

Any enabled, eligible human may create a space or channel and becomes its owner.
Any eligible human space member may create a topic. Human members may read
metadata. Bot access is limited to message operations, as described in MESSAGES.md.

Owners may add/remove members and appoint/demote moderators. Moderators may
add/remove ordinary members, but cannot change themselves, other moderators or
the owner. Owners cannot be removed/demoted through this API. Ownership transfer,
scope deletion and recovery of an orphaned owner are deferred; identity rebind
can restore an existing owner's principal.

SetMember accepts moderator/member/none; none removes membership idempotently.
Use the space ID for forum memberships and the channel's scope_id for chat.
Targets must be enabled human principals, or bots assigned only the member role. Removing an
existing membership remains possible after its principal is disabled.

Checking permission and changing state happen in one database transaction.
Every scope operation locks its scope before reading membership in a fresh
statement. This avoids using a pre-revocation snapshot after waiting for a lock.
Current-principal checks hold a shared principal lock through the transaction.
Membership, identity disable and rebind do not rely on client connection caches.

## Method shapes

All methods below belong to org.commons.Collaboration1.

| Method | Inputs | Result |
|---|---|---|
| CreateSpace | title: string | Scope |
| CreateChannel | title: string | Conversation |
| CreateTopic | space_id: string, title: string | Conversation |
| GetSpace | id: string | Scope |
| GetConversation | id: string | Conversation |
| SetMember | scope_id: string, principal_id: string, role: string | empty |
| ListSpaces | cursor: string, limit: u32 | ScopePage |
| ListConversations | ConversationQuery | ConversationPage |

Wire structs use the listed field order:
- Scope: id, kind, title, caller's role (all strings).
- Conversation: id, kind, scope_id, title, caller's role (all strings).
- ConversationQuery: kind, space_id, cursor (strings), limit (u32).
- ScopePage / ConversationPage: items (array of the corresponding struct),
  next_cursor (string, empty at end).

Query kind is empty/all, channel or topic. An empty space_id means no space
filter. A nonempty space_id requires access to that space and cannot accompany
kind=channel. Titles are trimmed, limited to 200 UTF-8 bytes and reject control
characters. Pagination orders by ID, not creation time.

New errors use org.commons.Collaboration.Error:
- AccessDenied: unknown or inaccessible resource, identical public message.
- InvalidInput: malformed identifiers, titles, filters, roles or page sizes.
- InvalidCursor: mismatched, expired, tampered or pre-restart cursor.
- Unavailable: database/identity infrastructure failure, no private metadata.
- Conflict: reserved for subsequent revision-aware operations, not emitted here.

Existing identity methods retain their original standard D-Bus error names.

## Pagination

The server cap defaults to 100 and is configurable with
services.commons.collaboration.maxPageSize (1-1000). The CLI defaults to 50;
pass --limit explicitly when deploying a smaller cap.

Cursor tokens are HMAC-authenticated, bound to principal, filters and page size,
and valid for five minutes. They contain no authority and grant no access.
The signing key is ephemeral: restart invalidates cursors, and clients must
restart listing. Tokens are encoded, not encrypted; do not interpret or modify
them. Storage does not grow with the number of pagination requests.

Each page filters current membership in SQL before applying its limit. There
are no private totals or empty slots corresponding to hidden rows. A revoked
space-filtered query returns AccessDenied, including when it carries an old
cursor. Unfiltered listing simply omits inaccessible resources.

Pages are live views, not database snapshots. Concurrent inserts before an ID
cursor require a refresh from the beginning. Clients must deduplicate IDs.
No contract promises a stable count across membership/content changes.

## Example

With two already provisioned users, Alice runs:

```sh
commonsctl create-space Engineering
commonsctl set-member SPACE_ID BOB_PRINCIPAL_ID member
commonsctl create-channel General
```

Bob can then use:

```sh
commonsctl create-topic SPACE_ID 'Build discussion'
commonsctl conversations --kind topic --space SPACE_ID
commonsctl conversation TOPIC_ID
```

The channel stays private until its own membership is granted.

## Schema and validation

Schema 2 adds access scopes, memberships and conversations with constraints
preventing channel/space mismatches. Current startup migrates schemas 1-5 to schema 6, preserving
principals/reservations. See MESSAGES.md for the message schema. Failed migrations retain the prior
version and data. A schema-1 binary cannot read a schema-2 database; restore a
matching backup instead of downgrading the binary alone.

make collaboration-vm-test covers fresh-migration rollback, a seeded schema-1
upgrade (including failed upgrade recovery), the identity regression suite,
owner/moderator/member permissions, topic inheritance, private metadata denial,
cursor misuse, a configurable two-entry cap, revocation on one persistent
D-Bus connection, a forced database lock/revocation race, and reboot persistence.
