# Commons implementation roadmap

The numbered tasks in specs/ are the machine-readable work items. The product
contract is [SPEC.md](SPEC.md). Slices 000-021 are complete, including the guided network presentation, shareable demo assets, NixOS installation, account recovery inventory and first-run joining.
Release tagging and publication are separate.

The current milestone is [participant ease of use](UX.md). Slices 019-021 are complete;
022 is in progress and 023 is planned. Continue with 022; do not add more product features before reviewing
the integrated journey. Human usability evidence is separate from automated tests.

| ID | Slice | Dependencies | Result |
|---|---|---|---|
| 000 | Documents foundation | none | Existing file service, CLI and NixOS proof |
| 001 | Identity and collaboration runtime | none | Complete: Rust service, PostgreSQL, explicit Linux bindings |
| 002 | Conversations and access | 001 | Complete: channels, forum spaces/topics and enforced membership |
| 003 | Extensible messages | 002 | Complete: typed user/bot/system messages, safe retries, edits and history |
| 004 | Durable delivery and read state | 003 | Complete: durable catch-up, access-loss markers and monotonic read positions |
| 005 | Chat behavior | 004 | Complete: channel composition, mentions, capped unread summaries and bounded activity |
| 006 | Forum behavior | 004 | Complete: atomic topic opening, shared replies and revision-checked moderation |
| 007 | Profiles and settings | 005, 006 | Complete: revision-checked profiles, private preferences and notification policy |
| 008 | Desktop client | 005, 006, 007 | Complete: packaged Tauri/Svelte chat, forum and settings with native two-user tests |
| 010 | Node identity and network contract | 008 | Complete: persistent IDs and protocol boundaries |
| 011 | Remote identity | 010 | Complete: invite enrollment, device sessions, shared authorization |
| 012 | Network gateway | 011 | Complete: authenticated HTTPS operations, bounded polling and TLS qualification |
| 013 | Desktop connections | 012 | Complete: inspect/join/switch, isolated workspaces and native keyring sessions |
| 014 | Network qualification | 013 | Complete: server plus two clients, reboot/access tests and interactive QEMU demo |
| 009 | Alpha qualification | 014 | Complete: transactional restore, identity quarantine, fresh-VM recovery and alpha runbook |
| 015 | Network presentation | 009 | Complete: two visible machines, scripted walkthrough and hands-on exploration |
| 016 | Sharing assets | 015 | Complete: experiment introduction, screenshot gallery, rendered architecture and rebuildable share pack |
| 017 | NixOS installation | 016 | Complete: installation guide, ACME issuance/renewal, server/client examples and fresh-machine qualification |
| 018 | Account inventory | 017 | Complete: bounded root-only member/session discovery for pairing and revocation |
| 019 | First run and joining | 018 | Complete: welcome/returning states, private invitation handoff, explicit credential choices and optional profile setup |
| 020 | Daily navigation | 019 | Complete: community settings/labels, bounded recent/history windows, authorized location restoration and list return paths |
| 021 | Composing | 020 | Complete: bounded in-memory drafts, contextual replies, explicit send outcomes and safe actions |
| 022 | Recovery | 021 | In progress: same-account credential replacement qualified; actionable failures and settings clarity follow |
| 023 | Usability qualification | 022 | Planned: integrated native/accessibility checks and recorded first-time participant trials |

Implementation order is 010 through 014, then 009. Follow dependencies, not
numeric sorting; the network pivot defers local-only alpha qualification.
There must be no stacked feature branches. Each slice lists a suggested branch,
acceptance criteria, checks and a fallback. A fallback is a recovery option,
not permission to discard data or weaken access controls.

000 through 008 are evidence from the existing repository, not work to redo.
010 through 014 and 009 are complete. No release has been tagged or published.

For every completed slice:
- Put validation evidence and implementation/merge commits in its ARF context.
- Update this status table or its introductory status sentence.
- Keep SPEC.md consistent with the actual accepted design.
- Distinguish remaining limitations from passed acceptance criteria.

The target alpha supports direct desktop connections to community nodes.
Federation is deferred. The desktop supports local D-Bus and remote HTTPS connections.
