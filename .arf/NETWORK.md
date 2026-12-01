# Commons nodes and remote participation

Accepted direction, 2026-11-29; implementation status updated 2026-11-30.
Slices 010-011 persist identity and implement remote sessions. Slice 012 adds
the optional authenticated HTTPS adapter. The desktop still uses local D-Bus;
saved connections and multi-machine qualification remain 013-014.

## Product

A desktop connects to communities by HTTPS address or invitation. It remembers
several connections, maintains separate sessions and displays activity across
communities. A participant need not host anything or have a Unix account on the
server. A machine may run a desktop, host a node, or do both.

One node hosts one community initially. Node ID identifies the installation;
community ID identifies the membership/content domain. Both are random UUIDs
persisted in PostgreSQL, independent of hostname, display name and local UID.
Existing scopes, principals and content belong to the singleton community;
do not add redundant community columns to every table. Multiple communities
within one database are deferred and would require a separate isolation design.

Restore/move preserves both IDs. Independent installs generate different IDs.
Cloning a database does not create a new independent community. Never run the
original and its restored replacement as two writable authorities. Automatic
migration discovery, node signing keys and community forks are deferred.

## Service boundary

Local: desktop/CLI -> system D-Bus -> collaboration -> PostgreSQL.
Remote: desktop Rust host -> HTTPS -> collaboration HTTP adapter -> PostgreSQL.
Both adapters call shared application operations with an internally authenticated
actor. Initially the HTTP adapter runs inside the collaboration service, avoiding
an all-powerful separate gateway account or a second copy of business logic.
TLS termination can be a separately configured reverse proxy on the host.

Refactor UID-taking domain operations to accept a private caller context. Local
contexts originate only from the D-Bus sender; remote contexts originate only
from a verified session. There is no public 'act as principal' API and no UID or
author field accepted from the network. Authentication is rechecked alongside
membership inside the operation, including after authorization-relevant locks.
Never authorize using a cached enabled flag alone. Service accounts remain
non-login Linux users and no service runs as root to impersonate participants.

Local principals preserve explicit NSS/group/binding checks and reservation
history. Remote humans have no account or UID. Local and remote accounts are not
automatically linked by name, email or supplied principal ID. Account linking
requires a future explicit proof/admin flow. Bot/system provenance stays trusted;
initial network enrollment creates humans only, not bot or system actors.

## Enrollment and sessions (011)

Local root administration creates a single-use expiring invitation. The invite
identifies its node/community and records only a digest of a cryptographically
random secret. Redemption atomically consumes the invite, creates a remote
principal and creates a device session. It grants only scopes/roles explicitly
chosen by the administrator; no implicit access to all existing conversations.
Redeem must fail if its designated grants no longer exist or are no longer valid.

Use at least 256 random bits for invite and session secrets; store only digests
and compare securely. No passwords, email delivery or third-party identity
provider is required for the first alpha. A new device uses an administrator-issued
single-use pairing invite targeting an existing remote principal. This is explicit
account recovery/pairing, not a username-based identity lookup. Device labels are
untrusted display data. Enrollment retries need a documented recovery path;
never replay a consumed invitation into a second principal.

Sessions have absolute expiry, individual revocation and per-principal count
limits. Principal disable invalidates all sessions. Invites have expiry and
issuance limits. Limits are configurable with documented defaults and bounds.
No immortal tokens, authentication secrets in query strings, or tokens in logs.
Invitation URLs carry secrets in their fragment; the native app strips them
before making requests. Tokens are bearer credentials protected by TLS.

## Network contract (012)

Versioned JSON over HTTPS, with shared Rust request/response types and a checked
OpenAPI document before enabling the listener. Initial route shape:

- GET /v1/node: public node/community IDs, protocol version and implemented
  capabilities. No members, content, Linux names, UIDs or private configuration.
- POST /v1/enroll: invitation redemption or device pairing.
- POST /v1/operations: a strict tagged operation mapped to the existing content,
  settings and delivery APIs. Reject unknown/actor fields. Bearer session required.
- DELETE /v1/session: revoke the caller's device session.

Keep error codes stable (unauthenticated, access_denied, invalid_input, conflict,
resync_required, unavailable, rate_limited). Do not leak database errors or private
resource existence. Publish request, page, response, timeout, connection and rate
limits. Bind the application listener to loopback by default behind TLS. No
permissive CORS or cookie authentication; the native Rust host owns networking.
Test reverse-proxy trust and do not accept arbitrary forwarded identity headers.

Start with bounded polling of existing durable change pages. A wakeup stream can
be added later; it is not necessary for correctness. Reconnect resumes from the
saved per-principal cursor, with explicit rebuild on expiration. Reauthorize every
read/write and delivered change. Preserve idempotency keys for uncertain writes.
Repeated polling must not be confused with typing/presence or mark content read.

Discovery IDs are identifiers, not cryptographic proof. HTTPS certificate
verification authenticates the endpoint. Clients pin the first accepted node and
community IDs and reject unexpected replacements. Redirects must never forward
bearer tokens or invitations to another origin; initial clients reject redirects.
Only HTTPS origins are supported in shipped builds. No 'ignore TLS errors' flag.
Protocol major mismatch prevents joining; unknown capabilities are ignored.

## Desktop (013)

Add community -> inspect discovery -> accept identity -> redeem invite/pair ->
retain connection. A subsequent start uses that node's device session. Switching
communities cannot mix drafts, messages, cursors, retry keys or profiles. Namespace
all such state by node/community/principal, not by a conversation ID alone.
Connection generation guards discard late responses after switching/removal.

Store secrets in native Linux Secret Service through the Rust host; never in
localStorage, frontend state or plain config. If unavailable/locked, offer an
explicit session-only connection rather than silently writing a token to disk.
Connection metadata may persist without secrets. On removal, attempt remote
revocation, delete local credentials, and clearly report inability to revoke
while offline. Node outages must not disconnect other nodes. No public node
registry, background scanning or server-to-server trust is implied.

## Qualification (014 then 009)

Use one server VM and two client VMs with real TLS and packaged native clients.
The two remote members must have no Unix accounts on the server. Exercise join,
chat, forum replies, profiles/settings, conflicts, uncertain sends, revocation,
expired sessions, restart/reboot and independent second-node connection state.
Verify client identity pinning and credential deletion. Retain the existing local
D-Bus regression. Capture actual native screenshots and provide an interactive
bootable demo plus instructions; QEMU tests alone are not VirtualBox qualification.

Then complete 009 backup/restore into a fresh host, including retained node IDs,
local binding reconciliation and session revocation procedure. Measure the real
fixture and document limits; do not extrapolate production capacity. No federation,
remote Documents service or unsupported release claims.

## Implementation seams for 011

The current `Actor` embeds the D-Bus `CurrentUser` (account and UID). Split that
into a transport-neutral principal/kind and a local-only response. Domain
operations in access, messages, delivery, chat, forum and settings currently
take `uid: u32`; replace that input consistently, not just in send-message.
Keep authentication context constructors private to trusted adapters.

Schema 3's `principal_identity_shape` requires every human/bot to have an account
and UID. The remote migration must explicitly distinguish local and remote
identity modes, preserve historical reservations, and reject half-present local
bindings. Do not use a sentinel UID or allocate fake Unix users.

Activity leases currently retain a UID and recheck NSS when read. Remote leases
must retain a session reference that can be revalidated without retaining bearer
secrets. Define multi-device lease aggregation and ensure session revocation
removes that session's activity without taking another active device offline.

Cursor and retry ownership already use principal IDs. Preserve those contracts,
but authenticate sessions on every retry and change-page read. Do not treat a
valid old cursor or request key as a current access grant. Session expiry during
lock waits requires an explicit fresh check before committing an operation.

### 011 implementation boundary

Slice 011 implemented remote identity/session support behind the Rust service API
and root-only local administration. It shipped without a network listener. The shared
operations use a private Local/Session caller context and a transport-neutral
principal. Session digests identify device leases; activity aggregates valid
leases by principal. Principal/session locks serialize revocation with accepted
operations, and commit checks reject absolute expiry after lock waits.

Invitation and session resource limits are configurable in the daemon/NixOS
module. Device pairing requires a root-issued invite for an existing remote
human. Consumed-invite status supports recovery until record expiry. The first
network adapter is implemented in slice 012 as described below.

### 012 implementation boundary

The optional in-process HTTP adapter exposes the four versioned routes above,
with strict shared Rust wire types and a checked OpenAPI 3.1 document. The NixOS
module terminates TLS through nginx and binds the upstream to loopback. Runtime
certificate provisioning and renewal remain the operator's responsibility.

Each operation uses the existing session and domain authorization path. The
adapter bounds request/response size, pages, connections, concurrent requests,
deadlines and node-wide request/enrollment rates. Fixed rate windows reset on
restart; these are not per-user quotas. Timed-out writes require the original
retry key or revision-aware reload because their outcome may be uncertain.

See applications/collaboration/NETWORK.md for deployment and wire details.
Desktop enrollment, saved credentials, identity pinning and connection isolation
remain 013. Separate server/client VMs and native screenshots remain 014.
