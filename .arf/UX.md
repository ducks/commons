# Commons UX milestone: easy to join, easy to use, clear to recover

Status: slices 019-022 implemented and qualified, 2026-12-16. Slice 023 remains
planned. Recorded visual follow-ups and an unexplained intermediate local disconnect
remain part of that qualification; this is not usability or accessibility signoff. Acceptance evidence is in their numbered specs/ files; automated
checks do not replace the participant study planned in 023.

Ease of use is the priority for the next milestone. An invited participant should
be able to join, recognize where they are, have a conversation, return later, and
recover from ordinary failures without understanding the service architecture.
Linux integration remains the foundation; it need not dominate everyday screens.

## Audience and boundary

Primary: a participant with Commons installed and a private invitation from an
operator. They should need no terminal, SQL, UUID transcription, or external guide
for the normal join/chat/forum/return journey.

Secondary: an operator who can administer their NixOS host using INSTALL.md.
This milestone improves their invitation handoff and support instructions. It
does not claim no-CLI hosting or add remote root administration. System installation,
public DNS/TLS qualification and arbitrary Linux desktop packaging remain separate.

The product stays an experiment. The next outcome is a usable existing product,
not more applications, federation, a new transport, or a custom desktop shell.

## Audit of the current experience

These are code/screenshot observations, not findings from a user study. Reviewed
baseline: `d52664a`, App.svelte, Workspace.svelte, Message.svelte, Settings.svelte,
style.css, the desktop credential guide, and the recorded demo/installation images.

| Observation | Likely friction | Planned response |
|---|---|---|
| App always selects This computer and mounts its service workspace | Remote-only installation opens on a failure/reconnect screen | 019: intentional first-run and returning states |
| Join exposes node/community UUIDs, capabilities, invitation secret and keyring vocabulary | Participant must understand infrastructure before talking | 019: one private invitation handoff, clear review, optional technical details |
| Connection tools and principal ID fragment remain above conversations | Setup and removal compete with daily actions | 020: compact community switcher and connection settings |
| No human community name beyond hostname | People need to recognize the destination | 020: explicit local label with hostname always available; no implied verified server name |
| Conversation and tab changes call clearView, clearing draft/reply/edit state | Ordinary navigation loses work | 021: bounded in-memory draft handling and clear discard rules |
| Replies show a UUID fragment; mentions enumerate only authors in the current page | Context and recipient selection are hard to understand | 021: authorized reply preview and truthful mention scope |
| Message browsing starts with the ordinary chronological page; list pagination is Next/Refresh | Catching up and returning from a topic are cumbersome | 020: bounded recent/unread entry and clear history navigation |
| Successful writes and incoming activity occupy generic banners | Routine work adds visual noise | 021: contextual send/activity state |
| Expired credentials cannot be replaced while a community is connected | Recovery requires removing and joining again | 022: explicit reauthentication for the same pinned account |
| Remove community discards state immediately; hide is an immediate operation | Easy to lose work or content accidentally | 021/022: consequences, confirmation and honest undo availability |
| Shell colors are hard-coded separately from workspace theme | Appearance and focus visibility can be inconsistent | Cross-cutting theme/accessibility acceptance |

Existing strengths to retain: native application integration, separate community
workspaces, safe text rendering, server-side permissions, idempotent sends,
revision-aware edits, explicit credential storage and failure clearing.

## Interaction contract

### First run and joining (019)

- With no saved community and no usable local service, show a welcome screen with
  **Join a community** as the primary action. Explain local hosting as an optional
  route to the installation guide, not a failed connection. Local D-Bus discovery
  must remain bounded and must not repeatedly activate a failing service.
- With a usable local service, offer it without assuming every user hosts one.
  With saved communities, restore the last selected non-secret connection key;
  if it is gone, choose another saved community or welcome. Never briefly render
  private content from a previous account while resolving the destination.
- Let an operator explicitly export versioned private invitation text combining
  the HTTPS origin, expected node/community IDs and one-time invitation. Accept
  it by paste in the app, with address/code entry as a fallback. Preserve the
  current CLI JSON format by default. Do not add OS URI handlers or bearer URLs
  for this slice. Use explicit paste, not background clipboard inspection. Bound
  and strictly validate imported text before any request.
- Show a short destination review before redemption: hostname, optional local
  label and a clear Join action. Fetch discovery over verified HTTPS and compare
  the bundle's expected IDs before sending the secret. Manual entry remains
  trust-on-first-use with IDs available in details and explicit acceptance.
  Slice 019 ships hostname review; optional local labels are deferred to 020's
  connection settings. An invitation's label would be untrusted text, not a
  certificate or identity proof.
- Explain **Remember this device** in ordinary language. Perform a keyring
  readiness check before consuming an invitation when remembering is selected.
  If unavailable, offer unlock/retry or explicit temporary access. Never silently
  fall back to plaintext storage or consume the invitation twice on retry.
- A successful join lands in the community with its available channels/forums,
  plus a skippable display-name step. A failed profile save does not undo enrollment.
  Distinguish an empty membership from a failed load; do not claim a scope does
  not exist merely because the participant cannot see it.

### Daily navigation and reading (020)

- Keep the current community, account and Chat/Forum location recognizable.
  Move device IDs, keyring actions and removal to community connection settings.
  Preserve a compact way to switch communities and see meaningful activity.
- Local labels are per-device preferences, not global identity changes. Keep the
  hostname visible in connection details and in any ambiguous destination review.
- Remember the selected scope and history position in memory when switching
  tabs/communities; reauthorize before restoring content. Define next/previous
  and Back to topics behavior, including lists spanning several pages.
- Opening a busy chat should reach a bounded recent window or the first unread
  window, with an obvious route to older messages and **Latest**. If the existing
  API cannot do this, add a bounded authorized query; do not scan an entire channel
  in the desktop or fetch every page before showing it. Specify a per-open request
  budget and validate it against a large synthetic history before implementation
  is accepted.
- Slice 020 chooses the latest window for chat and the beginning for topics.
  [MESSAGE-WINDOWS.md](MESSAGE-WINDOWS.md) defines the capped query, request
  budgets and authorization rules. The explicit read action retains monotonic
  position semantics: marking the shown boundary also marks earlier history,
  which the interface states beside the action.
- Keep explicit mark-as-read for this milestone, with a clearer label such as
  **Mark shown messages read**. Opening a community, loading background pages, or
  switching tabs must not silently mark unseen messages read. Automatic read
  tracking is a separate decision, not a cosmetic change.
- Loading, no membership, empty conversation, no topics, and failed fetch have
  distinct states and useful actions. Preserve the last good list during an
  ordinary refresh only while authorization remains valid.

### Composing and message actions (021)

- Preserve unsent text when navigating among authorized conversations in the
  same process. Key drafts by connection, principal and conversation. Pick and
  document finite draft-count/byte limits; warn before eviction or replacement
  instead of silently losing work. This milestone adds no on-disk content cache.
- Keep edit drafts distinct from new replies; navigation must not turn an edit
  into a new message. Show the author and a short authorized reply preview,
  with an unavailable-reference state when access or content is lost.
- A visible send button remains usable by keyboard. Use Ctrl+Enter to submit;
  Enter inserts a newline. Do not submit during IME composition. Show sending,
  sent, rejected, and outcome-unknown states next to the affected composer.
- An uncertain send retains its original request key and payload. Explain that
  retry confirms the existing attempt; never generate a new key automatically.
  Keep editing a new draft separate from a pending attempt. Do not offer an undo
  or cancellation that cannot undo a server write already accepted.
- Keep mutation rejection copy actionable: topic closed, permission changed,
  too long, stale edit, and rate limit are different problems. Do not promise
  retained drafts after access loss, credential invalidation, removal or process
  exit. Ordinary unsent drafts are still cleared on loss of authorized state;
  only the existing bounded uncertain-send record survives a transient outage.
- Confirm Hide when it has no supported undo. Confirm destructive draft discard
  on connection removal/close where possible. Revision conflicts keep the edit
  separate until the user explicitly reloads or discards it.
- Mention selection must clearly describe its available recipients. A full
  searchable member directory and new mention syntax are not required here.

### Failures, settings and recovery (022)

| State | Primary action | Required boundary |
|---|---|---|
| Temporary network/service outage | Retry connection | Clear unauthorized/private views; no repeated enrollment |
| Rate limit | Show retry time, then retry | Honor server guidance; no busy retry loop |
| Locked/unavailable keyring | Unlock and retry, or explicit temporary access | No plaintext credential fallback |
| Expired or revoked session | Request a pairing invitation | Say operator help is needed; repeated reconnect cannot fix credentials |
| New pairing invitation | Replace this device session | Match pinned node/community and expected principal; retain the same account |
| Changed node identity, bad TLS or protocol mismatch | Explain and stop | No automatic trust reset or insecure retry |
| Permission removed | Explain changed access | Clear affected drafts/views and reauthorize; no stale preview leak |
| Removal while offline or keyring deletion fails | Report incomplete cleanup and offer retry | Never claim confirmed revocation or complete removal |

Reauthentication needs a dedicated host operation. Validate discovery before
enrollment and the returned principal before installing credentials; replacing a
device is not permission to switch accounts silently. If an unexpected account's
session is returned, reject installation and attempt to revoke it, reporting
unconfirmed cleanup. Stage credential/metadata
replacement so failure or process interruption cannot associate an old account's
workspace with a new secret. Retain the existing enrollment-loss/operator recovery
path when the response is uncertain. Never log secrets while diagnosing failures.

Group profile/preferences by the selected community and distinguish them from
device-local connection settings. Explain save outcomes and revision conflicts
near the edited field. Prefer a searchable supported timezone choice over requiring
an IANA identifier from memory. Maintain explicit changes and safe reload behavior.

## Accessibility and visual acceptance, every slice

- The join, navigation, compose and recovery journeys work with keyboard only;
  visible focus, meaningful labels, sensible focus restoration and no focus traps.
  An inactive community must not steal focus when it receives an event.
- Screen-reader announcements identify important state changes once, without
  reading every background poll. Test focus/labels automatically and do a native
  assistive-technology spot check; do not equate ARIA attributes with full support.
- Verify at 1280x800 and 800x600 native windows, 200% text scaling, light/dark/system
  appearance, long names, empty and multi-page data. Controls remain reachable
  without horizontal scrolling of the application shell. Timeline scrolling
  preserves reading position when messages arrive and keeps the composer reachable.
- One consistent theme covers the community shell, forms, banners and workspace.
  Measure ordinary text contrast at least 4.5:1 and controls/focus at least 3:1.
  Do not rely on color alone. This is an acceptance target, not current compliance.
- Reduce persistent generic banners and repeated infrastructure explanations.
  Keep diagnostics available under details. Do not hide recovery information that
  changes a user's decision or weaken the native security boundary for cleaner copy.

## Qualification and prioritization (023)

Implement in order: 019 first run, 020 navigation, 021 composing, 022 recovery,
then 023 integrated usability evidence. Finish and merge each feature before
starting the next. Each slice needs behavior tests and native screenshots; the
final pass combines the journeys and does not substitute for per-slice checks.

Technical gate: two independent clients against a community, both fresh and
returning accounts, empty/multi-page histories, keyboard navigation, default and
locked keyrings, uncertain send, service outage, expired session, access loss,
removal and cross-community isolation. Assert outcomes and request bounds, not
exact CSS or click counts. Synthetic fixtures must not require real credentials.

Human check: ask three first-time participants to join from a private invitation,
send a message, open a forum topic, switch communities, return to a draft, and
recover from one explained failure. Record task completion, assistance, wrong
turns and data-loss/confusion reports using synthetic content. No hidden telemetry.
Initial target: with an installed app, reachable prepared community and valid
invitation, at least two of three finish joining and sending within five minutes
from opening the app without a terminal or facilitator hints, and all can identify their
current community/account. Treat this as a target to test, not measured evidence.
Unannounced draft loss during supported navigation, duplicate send, wrong-community
write or unsafe recovery blocks signoff. Explicitly documented clearing on access
loss or process exit is assessed for understandable messaging, not offline durability.

Record automated results and human observations separately. If participants are
unavailable, report technical qualification with human validation pending; do not
mark the full usability milestone complete. Maintain a short ranked follow-up
list based on observations rather than expanding scope during every UI change.

Deferred until this pass is evaluated: no-CLI server provisioning, graphical
operator console, searchable full member directory, durable offline drafts,
automatic read tracking, OS notifications, rich text/uploads, federation, mobile,
browser frontend and a general desktop toolkit. Human community naming and an
operator onboarding workflow are candidates for the next review, not hidden
dependencies for this participant milestone.
