# Commons desktop

A native Tauri window with Svelte/TypeScript views for local and remote
communities. Local calls use D-Bus; remote calls use verified HTTPS from the Rust
host. Both use the same collaboration domain operations. The webview is bundled
into the application; remote pages and scripts are never loaded.

## Install and run

Import `nix/modules/desktop.nix` alongside the collaboration service module:

```nix
programs.commons.desktop.enable = true;
services.commons.collaboration.enable = true;
users.users.alice.extraGroups = [ "commons-members" ];
```

Root must provision and bind users and grant channel/space membership using
`commonsctl`. The desktop cannot administer OS identities or grant access.
Launch **Commons** from the application menu, or run `commons-desktop` as the
bound human user. Each Linux user gets their own authenticated service connection.

`make desktop-build` produces the package and desktop entry. `make desktop-check`
installs locked npm dependencies and runs type checks, renderer tests, native
request-decoding tests and Clippy. `make desktop-vm-test` boots real NixOS,
PostgreSQL, D-Bus and two isolated graphical sessions. It drives actual packaged
Tauri webviews using WebKit's W3C driver; screenshots live in the test output.

The desktop has its own Cargo workspace/lockfile and Nix shell so service builds
do not require GTK, WebKit or Node. The shared collaboration API remains a path
dependency. To build during development:

```sh
nix-shell nix/desktop-shell.nix
cd applications/desktop
npm ci
npm run build
cd src-tauri
cargo run
```

The **This computer** workspace requires the local service and explicit user
bindings. Remote community connections do not require a local collaboration
service or a Unix account on the community server. The NixOS VM test provides
an isolated, seeded environment without modifying host users or services.

## Behavior

- Chat lists attention counts based on saved notification policy and mute.
  Messages include trusted Human/Bot/System badges, author profiles and timestamps
  in the saved timezone. Literal names and bodies are rendered as text.
- Forum supports topic/opening creation, replies and owner/moderator closure or
  reopening. Editing/hiding uses the same message revisions as chat.
- Mention choices come from authors on the displayed message page. Sending still
  validates current channel membership. This is not a complete member directory.
- Read progress advances only with **Mark shown messages read**, through the last
  displayed message. This explicitly also marks earlier history read, as the UI
  explains. Opening, paging or switching does not advance the marker.
- Settings use optimistic revisions. A stale form reports conflict and offers
  explicit reload. Saved theme applies to the actual window immediately.
- Notification preferences drive attention badges and generic in-app notices.
  Initial history does not trigger notices. Deduplication is bounded to 1,000 IDs
  per client session; there is no durable notification inbox or system notification.
- Sidebar and topic lists combine at most 20 server pages per display page, with
  Next, Previous and First paths. Back to topics restores the current list page.
  List back stacks retain at most 100 cursors; First is always available after that.
- Chat opens a recent window; forum topics open at their beginning. Older/Newer
  and Latest use one authorized positional-window query, returning at most 20
  messages or the smaller server limit. Opening chat costs at most 23 service
  calls including profiles/preferences, forum 24, independent of history length.
  No client scan or fill loop is used. See [the window contract](../../.arf/MESSAGE-WINDOWS.md).
- Tab restoration retains IDs and window boundaries in memory and reauthorizes
  before loading bodies. Switching communities hides the previous workspace while
  it refreshes the destination's authorization. Access loss clears saved locations.
  Drafts also survive authorized conversation/tab navigation in process memory.
- New-message, edit and new-topic drafts remain separate. Each workspace permits
  32 saved entries, 64 KiB serialized per entry and 256 KiB total. Exceeding a
  limit blocks navigation with an explanation; no draft is silently evicted.
  Inputs are bounded to 16,384 UTF-16 code units (topic titles: 200). Access loss,
  disconnect, removal and process exit clear ordinary drafts; there is no disk
  cache or promise to intercept native-window closing.
- Ctrl+Enter submits; Enter inserts a newline and IME composition never submits.
  Authorized composer reply previews are capped at 240 characters and add at most
  two requests to the navigation budget. Timeline previews use only the current
  authorized window; unavailable/hidden references never reuse cached bodies.
- Unknown sends retain the original payload/key and block replacement by a new
  attempt. Retrying does not submit or clear a newer draft. Rejected retries keep
  the original record until confirmed or access is lost. Revision conflicts keep
  edit text separate and offer confirmed reload/discard. Hide, draft discard and
  connection removal explain their consequences and require confirmation.
  See [the composing contract](../../.arf/COMPOSING.md).
- Connection maintenance and per-device community labels live in **Community
  settings**. Labels have an 80-byte UTF-8 limit, are rendered as text and do not
  change pinned identity. Remembered labels live in private connection metadata;
  temporary connections keep labels only for this process. Hostnames and account
  IDs remain available in connection details. The selected account's theme applies
  to both the workspace and community shell.

## Access, recovery and host boundary

The service and connection host commands accept closed, tagged operation enums.
No shell, filesystem access, arbitrary D-Bus destination, identity administration,
UID or bot-author override is exposed. Connection requests accept only HTTPS
origins and call fixed versioned paths. The capability grants these commands only
to bundled content in the main window. CSP blocks remote scripts, frames,
objects and navigation through forms. No HTML or Markdown interpretation occurs.
See Tauri's [capabilities documentation](https://v2.tauri.app/security/capabilities/)
for the underlying host-command permission mechanism.

A persistent system-bus connection authenticates the real process UID. Requests
time out after eight seconds. The UI polls bounded durable change batches every
1.5 seconds with no overlapping polls, rechecks selected conversation access,
and refreshes visible lists. Access loss or service failure clears displayed
content, profiles, drafts and lists. Revocation cannot retract content already
seen; clearing happens on the next completed authorization check. Explicit
reconnect rebuilds state after recording a new journal head. Expired cursors
also require a rebuild. No content cache is written to browser storage.

Disabled or unavailable live activity is shown explicitly without disabling content
workflows. Presence and typing use service leases and stop refreshing when the view closes;
they may remain visible until the configured lease expires. They are descriptive,
not delivery guarantees. Missing privileges remain service errors, never inferred
from hidden buttons.

## Remaining scope

Linux desktop only. Federation, rich text, attachments, full member
search, OS notifications, administrative membership UI, arbitrary plugins,
full-text search and backup/restore qualification are outside this slice.
Alpha qualification is slice 009. A native-window test does not establish support
for every Linux desktop, compositor or graphics driver.


## Connect to communities

First launch checks local access once, with the eight-second D-Bus deadline. With
no usable local service or saved connections it shows **Welcome to Commons**.
Returning users resume their last selected community when available, falling back
to another connection or local access. Selection is a non-secret key in a private
`selection.json` next to connection metadata. No content is restored before access.

An operator can export a private desktop invitation:

```sh
commonsctl issue-invite --scope CHANNEL_UUID --desktop-origin https://community.example.org
```

Share the entire JSON privately. The default CLI output stays unchanged without
`--desktop-origin`. In Commons, paste into **Private invitation**, choose **Review
invitation**, then accept the destination. Version 1 contains `version`, `origin`,
`node_id`, `community_id`, `invite_id`, `expires_at_ms` and `secret`; unknown/duplicate fields and unsupported
versions are rejected. Text is limited to 4096 UTF-8 bytes, origin to 1024 bytes,
code to 256 ASCII alphanumeric/hyphen/underscore bytes, and identities to canonical
UUIDs. Retain `invite_id` for `commonsctl invite-status` if enrollment is interrupted;
expiry is enforced by the server. TLS and both expected IDs are verified before any code is sent. No clipboard
polling, public invitation URL, or automatic redemption is used. Local display
labels remain part of slice 020.

A successful join offers a skippable display-name step. Profile errors leave the
connection usable. An uncertain enrollment blocks another submit until explicit
review; ask the operator to check invite status before using a new pairing invite.


Enable HTTPS on the server using the collaboration [network guide](../collaboration/NETWORK.md).
In the desktop, choose **Add community**, enter its HTTPS origin, and inspect the
node/community IDs. Accept that identity and paste an administrator-issued
invitation secret. Invitation creation and device pairing remain root-only server
administration; a participant never needs a Unix account on that server.

The client requires trusted TLS, rejects redirects and protocol major mismatches,
and rechecks the pinned node/community IDs before sending credentials. Paths,
embedded credentials, queries and fragments are rejected in addresses. Use the
address and secret fields separately. The first join pins the IDs; unexpected
replacement requires explicit removal and joining again. Unknown capabilities
are ignored. One connection per community and up to 16 connections are supported.

**Remember this device** uses an already-unlocked default Secret Service
collection (for example GNOME Keyring), with an encrypted D-Bus session. If it is
locked or unavailable, unlock it or explicitly uncheck that option before joining.
Session-only credentials stay in the Rust process and disappear when it exits.
**Save session** can persist them later. Session secrets are never returned to the
webview, localStorage, logs or ordinary configuration files. Invitation entry is
transient and cleared after joining or closing the form.

Non-secret metadata lives at the Tauri application config path, normally
`~/.config/org.commons.Desktop/connections.json`, with mode 0600. Pending keyring
writes/removals are recorded before the external action so interrupted replies
can be recovered. If saving fails after enrollment, keep the window open and
retry **Save session**, or remove the connection. Lost enrollment responses need
administrator invite-status/pairing recovery; do not blindly redeem again.

To recover an expired or revoked session, open **Community settings**, ask the
administrator for a pairing invitation for the displayed account ID, and choose
**Replace device session**. Finish **Save session** first if the original save is
incomplete. Confirming discards that community's unsent drafts and
pending retries. The host checks the saved origin, node, community and account;
an invitation for a different account is rejected and its session revocation is
attempted. Other communities stay independent.

Interrupted pairing pauses the workspace across restart. **Resume saved pairing**
verifies a staged credential before installing it. If the credential was lost,
**Clear interrupted pairing** leaves the workspace paused and explains the need
for administrator inspection/revocation and a new invitation. The last attempted
invitation is not retried. Session-only replacements stay session-only.
**Finish cleanup** retries revoking and deleting the previous saved session after
a successful replacement. Never treat an uncertain response as confirmed removal.

Each connection has a separate workspace keyed by node/community/principal.
Switching preserves its in-memory drafts and retry keys, while background polling
keeps other connected communities current. Inactive workspaces stop refreshing
presence/typing leases. Late responses update only their original workspace;
removal destroys it and discards outstanding results. Failures clear only that
community's private view. No drafts, content or cursors persist across process
exit. Saved credentials restore access, then authorized views are rebuilt.

Removal attempts remote session revocation and deletes the matching keyring item.
If offline, it reports that revocation could not be confirmed: the server session
can remain valid until expiry or administrator revocation. A locked keyring leaves
an explicit **Removal pending** entry, unusable for operations, with **Retry removal**.
Removing a community discards its unsent drafts and pending retries.

HTTP requests have a 5-second connect deadline, 20-second overall deadline and
8-MiB response cap. No proxy environment variables or insecure TLS option are used.
Network timeouts preserve send retry keys but do not prove a mutation failed.
Changing revisions still requires reload. The local D-Bus deadline is eight seconds.

`make desktop-connections-vm-test` builds two real HTTPS community servers and a
separate native desktop VM with Secret Service. The fixture uses disposable test
certificates; never deploy those keys. Broader two-participant network/reboot
qualification and the interactive demo remain slice 014, followed by alpha 009.

## Recovery guidance and settings

Disconnected workspaces explain whether the service is unavailable, the keyring
needs unlocking, the saved session expired or was revoked, permissions changed,
or the pinned identity, HTTPS certificate or protocol needs administrator help.
**Recover account** opens the saved connection's pairing controls. Connection
errors and completed pairing actions receive focus so keyboard users can find
the result. Identity and certificate errors never change the saved trust pins.

Rate-limited communities show a retry time. The host enforces the gateway's
`Retry-After` delay for manual and background requests to that origin; other
origins keep working. The supported value is delta-seconds from 0 through 86400,
with a 60-second fallback for absent or unsupported values. Cooldowns are
process-local; the server remains authoritative after restart. Drafts survive a
rate limit, while actions that make requests wait until the delay expires.

Community Settings offers a timezone search backed by that service's installed
catalog, capped at 50 matches. Search by city or region and select a result;
exact-name entry remains available. Profile/preferences saves report results by
the affected form and retain edits on revision conflicts. Reloading saved
settings requires confirmation before discarding either form's unsaved edits.
