# Commons implementation roadmap

The numbered tasks in specs/ are the machine-readable work items. The product
contract is [SPEC.md](SPEC.md). Slices 000 through 008 are complete.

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
| 009 | Alpha qualification | 008 | Two-user demo, native tests, recovery and packaged runbook |

Implementation order is numeric even where dependencies allow independent work.
There must be no stacked feature branches. Each slice lists a suggested branch,
acceptance criteria, checks and a fallback. A fallback is a recovery option,
not permission to discard data or weaken access controls.

000 through 008 are evidence from the existing repository, not work to redo.
009 (alpha qualification) is the next implementation task.

For every completed slice:
- Put validation evidence and implementation/merge commits in its ARF context.
- Update this status table or its introductory status sentence.
- Keep SPEC.md consistent with the actual accepted design.
- Distinguish remaining limitations from passed acceptance criteria.

The alpha is a local Linux collaboration product, not a remotely hosted forum.
A public network service needs a subsequent identity/transport/deployment plan.
