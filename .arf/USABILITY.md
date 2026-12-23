# Usability qualification (023)

Status: scoped technical pass complete, 2026-12-16. No participant trials or human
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
The local fixture retains the last 20 structured service errors with code, message
and callback elapsed time. Its deliberate invalid request verifies capture. Tauri's
`invoke` is read-only; the ineffective original wrapper was replaced with an
observer on its exposed callback map.

## Findings during the technical pass

- Native select chrome painted a light background over the dark palette. Selects
  now use explicit rendering and color schemes; control borders have stronger contrast.
- Recovery success notices could remain after returning to a community and a later
  revocation. They are now separate from persistent warnings and scoped to recovery.
- Settings feedback needs both focus and visible placement. The native check now
  requires the feedback paragraph itself to be focused and visible, allowing one
  pixel for fractional viewport rounding. The application explicitly reveals it.
- The earlier local disconnect reproduced as an eight-second service timeout.
  Separate real D-Bus timezone lookups took 12.149s and 11.641s in the diagnostic VM,
  including process startup. These are observations, not a general benchmark.
  The service now snapshots names into a connection-local PostgreSQL temporary
  table before becoming ready. Search and preference validation use that table;
  authorization, literal matching, ordering and result limits remain unchanged.
  First and repeated post-readiness lookups must meet the existing deadline.

The scoped native matrix passed. Failed probe logs remain part of the evidence.

Local diagnostic logs (not qualification passes):

- `/tmp/commons-023-native.log`: fixture could not locate `sh`; use an explicit shell.
- `/tmp/commons-023-native-final.log` and `/tmp/commons-023-atspi.log`: replace manual
  accessibility bus decoding with the standard AT-SPI client and supply its typelibs.
- `/tmp/commons-023-qualified.log` and `/tmp/commons-023-focus-native.log`: strengthen
  feedback focus checks to require the actual paragraph, reveal it explicitly and
  allow fractional viewport rounding. These failures alone did not establish a
  WebKit focus defect.
- `/tmp/commons-023-verified-diagnostics.log` and `/tmp/commons-023-catalog-probe.log`:
  verified timeout capture and slow direct catalog queries. The diagnostic probe
  used a longer deadline to measure the problem; qualification retains eight seconds.
- `/tmp/commons-023-catalog-native.log`: gateway passed in 172.09 seconds; the local
  run was interrupted with exit 143 before completion and receives no pass credit.
- `/tmp/commons-023-final-vms.log`: post-readiness timezone lookups took 0.420s
  and 0.896s. Settings contrast/scaling/focus, AT-SPI and 100,008-message navigation
  passed before a composing fixture read an unrendered new-topic field. Added
  explicit forum/field readiness waits; the complete run still receives no pass credit.
- `/tmp/commons-023-final-qualified.log`: the new-topic check passed; a later
  closed-topic check read the send button while it still displayed `Saving…`.
  Wait for the completed action and assert disabled `Send message`. No application
  deadlines or behavior were relaxed. Complete run receives no pass credit.

## Completed native evidence

Runtime commits: `8259564`, `e9c3d29`, `6b751f7`; final fixture corrections: `88930f9`.

- Gateway: `make gateway-vm-test`, 172.09s,
  `/nix/store/98g9cqm353dcq5d7prypf9vmqc7lkc5q-vm-test-run-commons-https-gateway`.
- Remote desktop: `make desktop-connections-vm-test`, 410.79s,
  `/nix/store/k9k3xv21774jx94j4mv3s2rn1wawxlpw-vm-test-run-commons-desktop-connections`.
  Log: `/tmp/commons-023-complete.log`. Inspected `recovery-revoked-session.png`:
  specific session-replacement guidance and the Recover account action are visible;
  no stale replacement-success notice or conflicting preserve-keys advice remains.

- Service: `make collaboration-vm-test`, 255.38s,
  `/nix/store/4mxikca4aa15js3mhygx303qk60qs561-vm-test-run-commons-remote-local-regression`.
  Includes timezone validation, DST formatting, authorization and restart/reboot persistence.
- Local desktop: `make desktop-vm-test`, 85.20s,
  `/nix/store/m56hrzkkdx49zyys3r3mvqxvbf4j3ax2-vm-test-run-commons-desktop`.
  Includes both timezone calls at the existing eight-second deadline, settings
  conflicts/reload, contrast/scaling, AT-SPI, outage recovery, 100,008-message
  navigation and composing. Final command was
  `nix-shell --run 'make -k desktop-connections-vm-test collaboration-vm-test desktop-vm-test'`;
  all three targets passed, log `/tmp/commons-023-complete.log`.
- Renderer: Svelte check, 32 tests and production build passed after the final UI
  changes (`/tmp/commons-023-focus-check.log`). Native package: five host tests passed.
  Workspace tests, Documents D-Bus integration and lint passed after the catalog
  fix (`/tmp/commons-023-catalog-check.log`). ARF/Python syntax checks passed.

The local output contains `screenshots/commons-screenshots/settings-contrast.json`
and `accessibility/commons-atspi.json` (78 nodes, including both settings save
buttons with button roles). Eleven enabled settings controls per theme were measured:

| Appearance | Minimum text contrast | Minimum outlined-control border contrast |
|---|---:|---:|
| Light | 6.62 | 3.64 |
| System (fixture resolves light) | 6.62 | 3.64 |
| Dark | 9.98 | 4.46 |

Inspected `settings-contrast-dark.png`, `settings-conflict-recovery.png` and
`settings-dark-200-percent.png`: dark selects are legible; conflict feedback text
is visible and focused; the scaled save action and text fit without horizontal
scrolling. In that initial run, the conflict paragraph sat at the top viewport edge and its
outer focus outline was cropped. The follow-up below resolves this observed defect. Broader focus visibility, whole-app contrast,
spoken announcements and actual screen-reader navigation remain human audit work.
These results do not claim full accessibility conformance.

## Focus clearance follow-up

Branch: `feat/settings-focus-clearance`, based on merged `0625ea9`.
The previous screenshot exposed a clipped focus outline even though the feedback
text fit. Settings focus targets now reserve eight pixels of scroll margin for
the three-pixel outline and its three-pixel offset. Native checks measure the
computed outer outline against all four viewport edges, rather than checking
only the element rectangle. The conflict case is also repeated at 200% root text
size in an 800x600 window, preserving the stale form edits and server revision.

Renderer check, 32 tests and production build passed. The native build completed
successfully after the interrupted session: `make desktop-vm-test`, 168.00 seconds.
Output: `/nix/store/0xji81mdfvnqlv1aa5xd14mlsyp3p5ps-vm-test-run-commons-desktop`.
Log: `/tmp/commons-focus-clearance-vm.log`.

Reviewed on 2026-12-23: `settings-conflict-recovery.png` and
`settings-conflict-200-percent.png` in that output's `screenshots/commons-screenshots`
directory both show the complete focus outline inside the viewport. The full
local suite also retained settings conflict/reload, AT-SPI, outage recovery,
large-history navigation and composing coverage. The existing remote/service
qualification belongs to the preceding pass; those suites were not rerun for
this settings-only CSS change.
The wider human accessibility audit and participant trials remain pending.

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
