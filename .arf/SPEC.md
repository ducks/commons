# Commons: collaboration on Linux

Status: implementation plan, updated 2026-12-10.
Documents, collaboration identity/runtime, conversation metadata/access and
shared messages, durable delivery, read state and CLI/API chat workflows are
implemented, along with CLI/API forum workflows, profiles/settings and a native
Tauri/Svelte desktop. Node identity and remote identity/session support are
implemented with HTTPS transport and saved desktop connections. Separate client
VMs qualify remote participation, and a graphical QEMU demo is available.
Fresh-machine recovery and the alpha acceptance runbook are qualified for the
NixOS evaluation environment. Release tagging/publication remain separate.
Slice 017 adds an installation workflow for existing NixOS hosts, with opt-in
ACME-managed TLS and separate server/desktop examples. Qualification uses a local
ACME authority; public DNS, routing and public certificate issuance require an
operator deployment. This does not create a distribution installer or hosted service.
Slice 018 adds root-only remote member/device inventory for account recovery.
It is bounded administrative D-Bus/CLI access, not a public member directory or
an audit log. No credential material is returned.

The current milestone is participant ease of use, defined in [UX.md](UX.md)
and slices 019-023. Slice 019 implements first-run welcome and returning selection,
bounded private invitation export/paste, credential choices and optional profile setup.
Slice 020 adds compact community settings, local labels, authorized location
restoration and bounded recent/history message windows. Its query and request
budgets are defined in [MESSAGE-WINDOWS.md](MESSAGE-WINDOWS.md).
Slice 021 implements bounded process-local drafts, separate edits, authorized
reply previews, keyboard/IME guards and explicit pending-send outcomes. Limits
and failure semantics are defined in [COMPOSING.md](COMPOSING.md). Ordinary
drafts clear on disconnect, access loss, removal and process exit; nothing is
stored on disk. Slices 022-023 remain planned: recovery and usability qualification
take priority over new applications or infrastructure.

## 1. Product and first milestone

Commons is its own Linux-based content and collaboration product. It is not
a Discourse rewrite or a compatibility layer. Discourse and discourse-rs are
behavioral references; neither their schema nor their code is a requirement.

The local foundation (000-008) is implemented. The next milestone is one node
hosting a community, with two people joining from separate machines through
their desktops. Clients remember multiple nodes with independent sessions.
Hosting is optional for participants. Initially each node hosts one community.

Chat, forums, users and settings remain the priority. Documents remains an
independent local service; network document access is not implied by this plan.
Linux users isolate services and support local administration. Remote members
must not need Unix accounts on the server. Local sessions remain supported.

## 2. Boundaries

In scope:
- Stable principals with explicit local bindings or authenticated remote sessions.
- Invite-based membership, HTTPS operations and resumable updates.
- Multiple saved community connections in the desktop.
- Extensible messages, conversations, membership and permissions.
- Chat channels and forum topics sharing message operations and persistence.
- Durable delivery catch-up, read positions and limited transient presence.
- Profiles, avatar selection from built-in choices, timezone and preferences.
- A Tauri desktop host with Svelte, TypeScript and CSS views.
- CLI access, NixOS integration, real integration tests and a reproducible demo.

Deferred:
- Discourse import, compatibility APIs and feature parity.
- Open registration, password login, OAuth and server-to-server federation.
- Voice/video, deployments, LMS and a generic service generator.
- A custom compositor, desktop environment or distribution installer.
- File uploads, linked document attachments, full-text search and reactions.
- Arbitrary third-party message schemas or executable plugins.
- Live collaborative document editing, end-to-end encryption and mobile apps.
- Executing arbitrary bot code. A test bot proves message provenance only.

No existing DiscourseOS code, data or accounts are silently migrated.

## 3. Runtime architecture

Use Linux facilities for process lifecycle, local identities, service
isolation and communication. Use PostgreSQL for relational collaboration
data. OS-native does not mean one file for every application object.

Initial service boundaries:
- Documents: the existing private file service, unchanged by this roadmap.
- Collaboration: one Rust service owning principals/profiles, conversations,
  messages, permissions, revisions, read positions and durable events.
- Desktop: a user-session Tauri application, not a privileged system service.
- CLI: another client of the same collaboration interface.

Chat and Forum are product views/modules, not separate daemons or duplicated
message backends. This keeps authorization and writes in one transaction.
Extract another service only when independent ownership or lifecycle justifies
the extra authentication, failure handling and consistency work.

Workspace layout: documents, collaboration, collaboration-api and the
collaboration NixOS module and desktop are implemented:

```text
applications/
  documents/                         existing service and CLI
  collaboration/
    Cargo.toml
    src/lib.rs                       domain modules and application operations
    src/main.rs                      service entry point
    src/bin/commonsctl.rs            CLI
    migrations/
  desktop/
    src/                            Svelte/TypeScript/CSS
    src-tauri/                      Rust host and narrow Tauri commands
crates/
  collaboration-api/                versioned transport types and client bindings
nix/modules/
  collaboration.nix
  desktop.nix
tests/
  collaboration/
  desktop/
```

Do not require the service to depend on the desktop/webview toolchain.

Local path: Svelte -> named Tauri command -> Rust host -> system D-Bus ->
Collaboration -> PostgreSQL. The CLI uses the same D-Bus operations.
No generic shell execution or arbitrary D-Bus proxy command in the UI.

The service runs under a dedicated non-login account, with private state,
minimal systemd privileges and a local database connection. The NixOS module
owns installation and credentials/configuration. Administrators provision
local bindings through normal OS administration. Remote membership follows
NETWORK.md and does not automatically create Unix accounts. The profile page cannot
create Unix users, change passwords, run sudo or change group memberships.

Slice 001 provides org.commons.Collaboration1 GetCurrentUser and Ready, plus
root-only BindUser, DisableUser and RebindUser operations. Rebind requires a
disabled principal and its expected previous UID. Historical account/UID
reservations remain attached to the same principal. See the service guide at
applications/collaboration/README.md for provisioning and failure behavior.

Slice 002 adds channel/space/topic metadata, owner/moderator/member access,
topic permission inheritance and authenticated cursor pagination. See
applications/collaboration/ACCESS.md for the implemented version-one wire
contract, configurable page cap and cursor expiry. Schema 3 adds messages.
Ownership transfer and scope deletion remain deferred. The legacy CreateTopic call creates metadata only; the forum workflow uses
OpenTopic to create metadata and its opening message atomically.

Slice 003 adds typed user/bot/system messages, stable positions, caller-scoped
retry keys, revision-aware edits, tombstones and authorized revision history.
See applications/collaboration/MESSAGES.md for the wire contract, bot provisioning,
configured byte limits and schema-3 migration. Slice 004 adds durable catch-up and read state; rendering remains planned.

## 4. Identity and authorization

An application principal has an opaque stable ID, a kind (human, bot, system),
and active/disabled status. A human binding records the provisioned Linux
account and UID. Resolve the caller from the authenticated D-Bus connection,
never an author ID or UID supplied in a request.

Binding is explicit administrative provisioning, not automatic on first call.
Record retired bindings and reject UID/account reassignment until an explicit
administrative rebind. Linux cannot distinguish a deleted and recreated account
with the same numeric UID by itself. Account removal/reuse must include Commons
deprovisioning; detect configuration inconsistencies and fail closed. Do not
claim that UID authentication alone solves account lifecycle.

Linux groups govern coarse eligibility to use Collaboration. Conversation
memberships and roles govern individual content access. A service account
speaking to PostgreSQL represents the service, not the original human:
the service must enforce application permissions on every operation.

Roles:
- System administrator: provisions bindings and bootstrap configuration.
- Conversation owner/moderator: manages membership and moderation in that scope.
- Member: reads and contributes where permitted.
- Disabled principal/nonmember: denied.

No anonymous or automatically world-readable conversations in the alpha.
A forum space owns membership inherited by its topics. Chat channels have
their own membership. Topic-specific membership overrides are deferred.

Membership changes take effect for subsequent reads/writes/delivery, including
already connected clients. Previously delivered data cannot be recalled.
Recheck membership when delivering events; invalidate local cached views on
access loss. Error responses must not reveal private titles or message bodies.

System administrators can control the machine and database; this is not a
security boundary against root. Client UI hiding is never authorization.

## 5. Shared message model

Message type and conversation kind are independent. A BotMessage can be in
a chat channel or a forum topic. Do not encode "chat message" and "forum post"
as unrelated base objects.

Illustrative Rust composition, not a frozen wire schema:

```rust
struct MessageBase {
    id: MessageId,
    conversation_id: ConversationId,
    author: PrincipalId,
    position: u64,
    created_at: Timestamp,
    revision: u64,
}

struct UserMessage {
    base: MessageBase,
    content: TextContent,
}

struct BotMessage {
    base: MessageBase,
    content: TextContent,
    invocation_id: Option<InvocationId>,
}

struct SystemMessage {
    base: MessageBase,
    event: SystemEvent,
}

enum Message {
    User(UserMessage),
    Bot(BotMessage),
    System(SystemMessage),
}
```

The base contains universal identity, ordering and lifecycle properties.
Bodies belong to extensions: a system event can be rendered without storing
invented prose or assuming a human author. Rust composition/tagged variants
provide extension without class inheritance.

Persist shared fields once in a messages table. Store versioned, validated
type-specific payloads with an explicit kind. JSONB is acceptable for those
payloads; unvalidated arbitrary metadata is not. Fields that need uniqueness,
relationships or frequent filtering belong in relational columns/tables.

Human and bot sends use distinct validated operations. The caller's binding
determines authorship. A human cannot impersonate a bot or system principal.
Only internal domain transitions create SystemMessages, in the same transaction
as the action. Bot credentials are dedicated OS identities, not display labels.

Adding a message kind requires a registered schema, validation, migration or
compatibility policy, safe rendering and permissions tests. Older clients render
an explicit unsupported-message placeholder rather than dropping the position
or interpreting unknown payloads as HTML.

Conversation kind (channel/topic) supplies behavior and context. Shared operations
cover send, fetch, edit, tombstone, history and read position. Type rules decide
which operations are legal: human authors can edit their own eligible messages;
bot principals may edit their own content; generated system events are immutable.
Moderators may hide content with an attributable moderation event.

Slice 006 adds atomic OpenTopic with principal-scoped retry keys, current topic
state, space-scoped paginated lists, and revision-checked close/reopen/rename.
Topic metadata revision is independent of message revision and position. Space
owners/moderators manage topic state and titles; authors retain the shared
edit/hide rights for their own messages. Closure blocks all new human/bot sends
through the shared send path, while allowing retries of already accepted sends.
State/title changes create attributed system messages in the same transaction.
Existing metadata-only topics are preserved. See applications/collaboration/FORUM.md
for the exact CLI/API and compatibility boundary.

## 6. Conversation and persistence contracts

Core records:
- principals, Linux bindings, profile/settings with revision.
- conversations with channel/topic kind and next-message position.
- forum spaces and topic metadata (title, space, open/closed status).
- memberships/roles, with forum-topic access inherited from its space.
- messages, immutable message revisions and tombstones.
- per-user conversation read positions.
- request idempotency records and durable change events.

A channel and topic share message storage. Forum title/category-style organization
does not get squeezed into MessageBase. A topic's opening contribution is its first
message. Replies point to a message in the same conversation; cross-conversation
reply references are rejected. Nested visual threading is deferred.

Ordering uses server-assigned per-conversation positions, not client clocks.
Allocate positions and insert messages transactionally, with unique constraints.
Positions never change on editing or deletion. Gaps are permitted; clients must
not infer missing access or corruption solely from a gap.

Creation accepts a caller-scoped idempotency key. A retried identical operation
returns the original message identity with its current authorized view, including
any edit or tombstone; reusing its key for a different payload is an error.
Do not replay cached historical bodies after a hide.
Retain keys for the lifetime of the alpha data set. A later retention policy
requires an explicit retry window. Editing requires expected revision and returns
a conflict with an authorized current revision; never silently overwrite.

Message content is versioned Markdown source. Rendering escapes raw HTML and
restricts links. Never execute stored content or fetch arbitrary remote media.
An edit preserves history. A deletion leaves a tombstone at the same position,
with normal readers unable to retrieve the old body through history/events.
Restricted moderation/audit access needs a separate explicit policy and is not
implemented by ordinary history. Physical erasure is deferred.

PostgreSQL schema migrations are ordered and checked at startup. Fail closed
when the binary does not support the schema. Do not promise binary rollback
after an incompatible migration; restoration uses a matching backup and release.

Initial operational limits are configuration, not assumptions about hardware:
message bytes, page size, event batch size, per-principal send rate, connection
count and presence timeout. Choose documented conservative defaults in the
implementation and test small limits. No unbounded history or fan-out buffers.

## 7. Local API and live delivery

Start with a versioned D-Bus interface such as org.commons.Collaboration1.
Specify typed request/results and stable errors before desktop integration.
Indicative operations, finalized in slice 002/003:
- GetCurrentUser, Get/UpdateOwnProfile, Get/UpdateOwnPreferences.
- ListConversations, CreateChannel, CreateTopic, ManageMembership.
- ListMessages, SendUserMessage, SendBotMessage, EditMessage, HideMessage.
- MarkRead, FetchChanges, SetPresence, SetTyping.

Errors distinguish invalid input, unauthorized/unavailable resource, conflict,
rate limit, unsupported version and transient failure without leaking private data.
Opaque pagination cursors are validated against caller, resource and filters.

D-Bus notifications are wakeups, not a durable queue. Commit mutations and event
records in one database transaction. Clients fetch authorized changes using a
durable cursor, then reconcile their view. Disconnects/restarts must not lose
accepted messages; events may be processed more than once.

Do not broadcast private message bodies, private titles or resource identifiers
in unrestricted bus signals. Use directed notifications to authenticated connected
clients, or a payload-free wakeup plus authorization-filtered fetching. Recheck
access during catch-up and immediately before delivery.

Event cursors and message positions are distinct. Revoked conversations require
cache invalidation even when their content is no longer readable. The event API
must represent an authorized access-loss marker without leaking new content.
If a cursor predates retention, return resync-required; the client rebuilds only
its currently authorized state. Read positions are monotonic per user/conversation.

Slice 004 uses per-principal reference-only journals, with sequence counters and
cursor signing keys persisted in PostgreSQL. FetchChanges checks current scope
access and delivers targeted access_lost markers for cache invalidation. Empty
pages may advance over suppressed references; has_more controls continuation.
Clients call BeginSync before clearing/rebuilding authorized state, then replay
changes since that cursor. Delivery is at least once; reconcile by resource ID
and current revision. Retention is a configurable event count per principal;
expired cursors explicitly require a full resync. Wakeups are empty periodic
broadcasts independent of mutation activity, with configurable interval or
poll-only mode. See applications/collaboration/DELIVERY.md for the wire protocol,
read-position rules and recovery behavior. No per-subscriber queue is maintained.

Presence and typing are bounded, ephemeral, expire without a clean disconnect,
and are visible only to authorized conversation participants. They do not create
messages or durable history. Notifications/preferences must not change access.

Slice 005 adds channel-only composition with explicit recipient IDs, persisted
atomically alongside the shared message. Recipient IDs are immutable send metadata;
text edits preserve them, and hiding suppresses them from normal reads/counts.
Unread summaries count visible user/bot contributions after the caller's read
position, excluding their own messages and system events. Counts are capped with
explicit saturation flags. Activity uses a globally bounded in-memory map of
principal/channel leases, with monotonic-clock presence/typing expiry and current
membership/NSS checks. Multiple clients for one principal share a lease. Activity
is independently disableable and never creates durable journal entries. See
applications/collaboration/CHAT.md for the API, CLI, limits and exact semantics.

## 8. Desktop experience and settings

One Tauri application initially, with Chat, Forum and Settings sections.
Use Svelte/TypeScript/CSS for the UI and a narrow Rust host for service calls.
A conventional desktop window, keyboard navigation, selectable text, readable
contrast and clear focus states matter more than a simulated desktop inside it.

Chat: channel list, message timeline, composer, unread state, reconnect indicator,
typing/presence where authorized. Forum: space/topic lists, topic creation,
opening message/replies, closed-topic behavior and unread state.
Both share message renderers for user/bot/system variants, with distinct
authorship badges that are not derived from editable display names.

Settings: own display name, built-in avatar choice, IANA timezone, theme,
notification level (all/mentions/none), per-conversation mute and read behavior
where defined. Keep identifiers immutable through the settings UI. Server-side
profile and notification settings persist in PostgreSQL; window geometry and
device theme override can remain local. Settings use revision checks.

For the first alpha, notification preferences drive in-app indicators/toasts
and badges; desktop system notifications, email and push are deferred.
Define exactly what each preference changes and test it. Do not offer inert
controls. Mention detection resolves explicit principal references, not merely
arbitrary text matching against display names.

Test the frontend with fixtures for rendering, but require native integration
tests through the actual Tauri host and actual service. Browser-only Playwright
tests do not demonstrate desktop IPC, permissions or packaging.

## 9. Validation and alpha acceptance

Use focused domain tests for invariants; real PostgreSQL tests for transactions,
concurrency, migrations and pagination; real D-Bus tests for caller identity;
and NixOS VM tests for installation, activation, privileges and restart recovery.

Required adversarial cases:
- Caller-supplied author, bot/system spoofing and UID binding conflicts.
- Nonmember reads/writes, inaccessible history, membership revocation while online.
- Concurrent sends, retried requests, conflicting edits and topic closure races.
- Private data leakage through signals, errors, pagination or change catch-up.
- Restart between database commit and notification; expired event cursors.
- Unsafe Markdown/links, unknown message kinds and stale settings forms.

The existing local regression uses two distinct Linux users and a test bot.
Network qualification additionally requires a server and two client VMs with
remote members that have no Unix accounts on the server (see NETWORK.md):
1. Provision both users, a shared channel and forum space.
2. Exchange chat messages and show bot/system variants truthfully.
3. Create a topic and reply using the same shared message machinery.
4. Edit with conflict detection, mark read and change settings.
5. Disconnect/reconnect a client and restart the service without losing messages.
6. Revoke one user's access; reject subsequent calls and clear affected views.
7. Reboot, then verify persistence and preferences.
8. Capture desktop screenshots at two window sizes and with non-default settings.
9. Restore the collaboration database backup into a fresh VM and verify bindings.

A successful Documents test is not evidence that any of these collaboration
features exist. Record commands, outcomes and commit IDs per completed slice.

## 10. Operations and delivery

NixOS is the first packaged/tested environment. PostgreSQL and D-Bus remain local.
No daemon runs as root merely to act as its users. Credentials never enter UI
bundles, logs or source control. Log operation IDs and failures, not message bodies.

Expose service readiness and actionable schema/configuration failures. Define
database backup/restore and binding reconciliation before declaring the alpha
ready. Existing Documents files are a separate backup domain; no whole-system
backup guarantee is implied.

Develop one slice per feature branch from main. Test it, commit through nix-shell
with hooks enabled, merge --no-ff, then begin the next branch. Release cuts use
YYYYMMDD tags and the same branch/merge discipline. No push/publish is implied
by this specification.

## 11. Risks and decisions to prove

- Local and remote authentication must converge on the same authorization
  checks without making the gateway a universal actor.
- The shared model must support real chat/forum behavior without a giant bag of
  nullable fields. Prove bot/system rendering and forum metadata separately.
- D-Bus live delivery is a transport choice to validate with measured traffic,
  not an assertion that desktop IPC automatically handles internet-scale chat.
- Tauri introduces a webview toolchain and native testing requirements. Verify a
  packaged client early in slice 008 before polishing all views.
- PostgreSQL is proposed for transactional relational state. If measured
  deployment constraints justify a different store, revise this plan explicitly.
- Full attachments, public access, advanced moderation and search remain future
  work; do not expand an implementation slice silently to include them.

### Slice 007 implementation notes

Profiles and private settings are implemented through the local D-Bus API and CLI.
Profile and global preferences share a revision; per-conversation mute has a
separate revision. The service exposes bounded attention summaries and current
per-message notification decisions, independent of read state and delivery.
Timezone affects explicit timestamp formatting. Slice 007 stored theme and
notification policy; slice 008 now applies them in the desktop client.
Public profiles require a shared scope or accessible authored message and never
expose Linux account names, UIDs or private preferences. Personal settings changes
emit a self-only durable invalidation with empty resource IDs. Public profile
refresh for other users is on demand. Explicit mentions currently originate from
chat composition; forum replies are not implicit mentions. See
[SETTINGS.md](../applications/collaboration/SETTINGS.md) for the operational contract.

### Slice 008 implementation notes

The packaged Tauri/Svelte client connects directly to the existing system-bus
service as its Linux user. A strict host operation enum and main-window capability
exclude arbitrary shell, file, bus-destination and identity operations. There is
no local HTTP bridge, remote login or webview credential store.

Chat and forum share escaped plain-text message rendering with trusted provenance,
unknown/tombstone fallbacks, author profiles, timezone-aware dates, revision-checked
edits/hiding and explicit read advancement. Forum adds topic creation and closure.
Saved themes, bounded attention badges, generic in-app notices and conversation
mute affect the UI. Mention choices are drawn from visible message authors and
validated by the service, not a complete member directory.

Display pages are bounded at 20 items; one-item service requests accommodate the
smallest configured limits. A non-overlapping 1.5-second poll catches up the durable
journal, reauthorizes visible resources and refreshes lists. Access loss or service
failure clears private views and requires explicit reconnect. Expired cursors cause
a full rebuild. No content is persisted in webview storage. Uncertain human sends
and topic creation retain their request key in memory for explicit retry.

Desktop-entry packaging and native WebKit automation are exercised in NixOS/QEMU
with separate Linux users and real D-Bus/PostgreSQL. Frontend fixtures are additional
rendering/race checks, not substitutes for that native path. See
[the desktop guide](../applications/desktop/README.md) for commands and limits.
Backup/restore qualification and the reproducible alpha runbook remain slice 009.

## 12. Networked communities

[NETWORK.md](NETWORK.md) defines the accepted network architecture and staged
contract. It supersedes the original local-only product scope, not the evidence
from slices 000-008. Network capabilities remain planned until their individual
acceptance tests pass. Alpha qualification (009) now follows 010-014.

### Slice 011 implementation notes

Schema 9 distinguishes local, remote and system identity modes. Local D-Bus
identity still uses NSS/group/explicit bindings; remote human principals have no
Unix account or UID. Domain operations accept a private caller context and check
current identity and membership in their transactions. Session expiry is checked
again before committing after lock waits. Sessions do not replace access rules.

Root-only D-Bus/CLI administration issues expiring single-use invitations, inspects
consumption for recovery, and revokes invitations or sessions. An in-process Rust
API enrolls remote members or pairs devices and calls shared operations using
hashed session credentials. This is groundwork for the HTTP adapter, not an
exposed remote endpoint. Disabling principals revokes their sessions and pending
pairing invites. Presence leases distinguish devices and aggregate by principal.

See applications/collaboration/REMOTE.md for limits, retention, recovery and
revocation semantics. Network transport and saved desktop connections remain
012 and 013; no desktop or network enrollment flow is shipped by 011 alone.


### Slice 012 implementation notes

The service now optionally exposes versioned HTTPS operations through an
in-process HTTP adapter and nginx TLS termination. Remote sessions invoke the
same domain operations as local D-Bus callers. Strict Rust request/response types
generate a checked OpenAPI 3.1 document; the network excludes root administration
and caller/author overrides.

Request/response size, pages, connections, concurrent requests, deadlines and
node-wide request/enrollment rates are configurable. Durable change polling and
idempotent send keys support recovery without a streaming transport. Runtime TLS
certificate provisioning and renewal remain operator responsibilities.

Real NixOS/nginx/PostgreSQL qualification covers the HTTP contract, remote
chat/forum/settings, revocation, persistence, rejected spoofing, configured limits
and uncertain-send retry. The existing local migration/content/permission/reboot
suite also passes. At completion of 012, the desktop still used local D-Bus;
saved connections and separate server/client VM qualification were reserved for
013 and 014 respectively.


### Slice 013 implementation notes

The Linux desktop now joins remote community nodes through verified HTTPS, with
explicit discovery/identity acceptance, invitation redemption, pinned IDs and
per-device sessions. The Rust host performs fixed-path typed operations and owns
credentials. The bundled webview does not load remote content or receive session
secrets. Local D-Bus remains available as a separate workspace.

Each node/community/principal has an independent workspace and native transport.
Drafts, read/sync cursors, settings, retry keys and activity stay isolated while
switching. Late results cannot enter another workspace, and removal invalidates
outstanding handles. Background polling pauses on rate rejection; inactive views
stop renewing activity leases. All content and drafts remain in memory.

Linux Secret Service stores sessions; session-only enrollment is explicit.
Non-secret metadata persists write/removal intent before keyring actions. A locked
keyring leaves an unusable pending-removal entry across restart. Offline deletion
reports unconfirmed remote revocation. Tests cover a real keyring and separate
HTTPS servers, plus the existing two-user local native desktop regression.

The NixOS service now waits for PostgreSQL role/database setup before starting,
fixing a boot race exposed by network-mode startup. The broader two-client network
qualification and interactive demo remain 014; backup/restore alpha work is 009.


### Slice 014 implementation notes

The three-machine network fixture proves two independent participants can exchange
chat and forum content without server Unix accounts. It covers uncertain-send
retry, outage clearing, server/client reboot, membership changes, revocation,
expiry and profile conflicts. The existing two-community isolation/TLS/keyring
fixture also runs with the shared native WebKit driver. Reports include screenshots,
guest memory/filesystem observations and database size for the small fixture.

The reproducible demo boots NixOS, LightDM/Openbox, Commons and its own HTTPS node.
A disposable invitation is placed on the clipboard at boot; content and saved
sessions persist. Fixture credentials/certificates and passwordless administration
make it unsuitable for production. The documented QEMU runner needs the host Nix
store closure; no standalone ISO or VirtualBox support is claimed. See DEMO.md.
Slice 009 is the remaining backup/restore and alpha release qualification.


### Slice 009 implementation notes

The recovery helpers take a private custom-format PostgreSQL snapshot and restore
only into an empty database. Restore and identity quarantine commit atomically:
all local bindings become disabled and all restored invitations/device sessions
are revoked. Content, principal/community IDs and settings are preserved. Explicit
administrative rebind uses the expected old UID; remote devices pair anew after
membership review. Documents and desktop keyrings remain separate backup domains.

The NixOS collaboration unit checks a persistent maintenance marker before any
activation. Recovery leaves that marker in place across reboot. Runtime systemd
masking alone did not override the generated NixOS unit in the acceptance test.
A real three-VM test covers changed/reused UIDs, content/settings preservation,
quarantine across reboot, rebind, refusal to overwrite data and atomic rollback
of an unsupported-schema archive. Service logs are checked for fixture credentials
and content. Trusted archives and the matching release/PostgreSQL major are required.

RECOVERY.md documents reconciliation, diagnostics and rollback. ALPHA.md assembles
the acceptance suite and a live Linux demo sequence. README includes the implemented
architecture diagram. This completes the implementation roadmap without tagging,
publishing or claiming production capacity, browser support, federation or a
standalone VirtualBox appliance.


### Slice 015 network presentation

NETWORK-DEMO.md and scripts/run-network-demo provide a guided two-window QEMU
presentation. Alice hosts the HTTPS community and a native desktop; Bob runs only
a desktop. Both enroll as remote participants with separate keyring credentials.
The same scenario proves bidirectional chat, forum replies, maintenance-mode
clearing and reconnection, then waits for hands-on use. Guest terminals show
hostnames and network interfaces so the Linux boundary remains visible.

The fixture uses full graphical Openbox guests, with guest-loopback WebKit control
for scripted UI actions. Production desktop settings are unchanged. Each launch
isolates VM state and artifacts, preserving the host compositor socket path on
Wayland. The driver enforces a one-hour limit. No host bridge or service deployment
is needed; 8 GiB RAM is allocated across two guests. Unattended acceptance and an
offscreen graphical rehearsal exercise the real packaged apps. This is a demo
workflow, not a new distribution, public release or video recording.
