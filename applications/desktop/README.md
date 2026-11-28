# Commons desktop

A native Tauri window with Svelte/TypeScript views for the local collaboration
service. Chat, Forum and Settings share the existing D-Bus API, PostgreSQL data,
message IDs, read state and authorization rules. The webview is bundled into the
application; there is no HTTP server or browser login.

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

The host computer must have the system service/bindings for a successful login.
Without them, the app shows its disconnected state. The NixOS VM test provides
an isolated, seeded environment without modifying host users or services.

## Behavior

- Chat lists attention counts based on saved notification policy and mute.
  Messages include trusted Human/Bot/System badges, author profiles and timestamps
  in the saved timezone. Literal names and bodies are rendered as text.
- Forum supports topic/opening creation, replies and owner/moderator closure or
  reopening. Editing/hiding uses the same message revisions as chat.
- Mention choices come from authors on the displayed message page. Sending still
  validates current channel membership. This is not a complete member directory.
- Read progress advances only with **Mark displayed read**, through the last
  displayed message. Opening a view does not silently mark unseen history read.
- Settings use optimistic revisions. A stale form reports conflict and offers
  explicit reload. Saved theme applies to the actual window immediately.
- Notification preferences drive attention badges and generic in-app notices.
  Initial history does not trigger notices. Deduplication is bounded to 1,000 IDs
  per client session; there is no durable notification inbox or system notification.
- Lists and message history use bounded display pages of up to 20 entries.
  The bridge requests one item per service page so administrator limits as low as
  one work. **Next** navigates lists, **Refresh lists** returns to their first page;
  message pages also have **Previous**. This is chronological history, not a
  virtualized infinite scroll or an activity-ranked inbox.
- Human sends and topic creation retain their request key after an uncertain
  failure; **Retry pending action** reuses the accepted request rather than
  creating a duplicate. These retries live only in process memory.

## Access, recovery and host boundary

The sole host command accepts a closed, tagged operation enum. No shell,
filesystem, arbitrary URL, arbitrary D-Bus destination, identity administration,
UID or bot-author override is exposed. The capability grants that command only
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

Local Linux only. Remote hosting/login, rich text, attachments, full member
search, OS notifications, administrative membership UI, arbitrary plugins,
full-text search and backup/restore qualification are outside this slice.
Alpha qualification is slice 009. A native-window test does not establish support
for every Linux desktop, compositor or graphics driver.
