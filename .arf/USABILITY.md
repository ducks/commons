# Usability qualification (023)

Status: technical qualification in progress. No participant trials or human
screen-reader observations have been collected. Do not infer usability from
scripted completion times.

## Technical evidence

Run `make desktop-vm-test desktop-connections-vm-test` inside `nix-shell`.
The local fixture measures rendered settings control text and boundary contrast
in light, dark and system appearance, checks 200% root text scaling at 800x600,
and reads the native AT-SPI tree through the accessibility bus. It retains
the existing two-client chat/forum, authorization, drafts, outage and large
history scenarios. The remote fixture covers joining, persistent and temporary
credentials, recovery and community isolation.

Computed contrast is not a whole-application audit. Screenshots must also be
inspected because native control chrome can paint differently from computed CSS.
The automated AT-SPI check verifies exposed names and roles; it does not verify
spoken order, useful announcements or screen-reader operability. System theme
follows the fixture's actual preference; both explicit palettes are tested.

Save exact commands, commits, Nix outputs, contrast JSON, accessibility tree and
screenshots in the task's evidence. Keep failed runs and their explanations.
The local fixture retains the last 20 service errors with operation, code, message
and elapsed time to investigate the intermittent disconnect observed in 022.

## First-time participant trials

Prepare two reachable communities, synthetic accounts, a private invitation for
each account, and an installed Commons desktop. Use no personal messages or real
production credentials. Explain that this is an experiment and that the observer
will take notes. Do not record audio/video or telemetry without separate consent.

For each of three people who have not used Commons:

1. Start from the welcome screen. Give the private invitation and ask them to
   join and send a greeting. Start the timer when the app opens.
2. Ask them to identify the current community and account.
3. Ask them to open a forum topic and reply.
4. Ask them to begin a chat draft, switch to the second community, then return.
5. Explain that their device session was revoked. Revoke that session, provide
   an invitation for the same account, and ask them to recover access.

Do not coach during an unaided task. If assistance is necessary, record when and
what was said, then help the participant continue. Never interpret abandonment
or confusion as a participant failure.

Target: at least two of three join and send within five minutes without terminal
use or hints, and all correctly identify community/account. A wrong-community
write, duplicate send, unsafe recovery or unannounced draft loss blocks signoff.

Record one row per task, using a pseudonymous participant ID:

| Participant | Task | Completed | Time | Assistance | Wrong turns | Observations |
|---|---|---|---|---|---|---|
| Pending | Pending | Not run | Not measured | Not observed | Not observed | No trial evidence yet |

## Human accessibility spot check

Use an actual Linux desktop with a screen reader, keyboard only, and both themes.
Inspect joining, community/account identification, draft navigation, settings
conflict/reload and revoked-session recovery. Check focus visibility and order,
labels, meaningful announcements, absence of repeated poll announcements, and
whether background communities steal focus. Repeat at 200% text scaling and a
narrow window. Record desktop, display scale, screen reader and version, task,
observed behavior and severity. Automated tree presence is not a substitute.

## Signoff

Maintain separate technical, human accessibility and participant results.
Keep 023 in progress until the human evidence is available and blockers are
resolved. Rank follow-ups from observed behavior rather than adding product scope.
