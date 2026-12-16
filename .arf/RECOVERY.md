# Recovery (022)

022 is implemented and qualified in two parts. Same-account device credential replacement
was implemented and qualified in `d048e55`. Recovery guidance, Retry-After handling,
supported timezone selection and settings conflict/reload UX are implemented in
`f1ff351`; the gateway, remote desktop and local desktop suites passed.

## Credential replacement

Credential replacement preserves the saved origin, node/community and principal.
A bounded private pairing invitation is checked against those pins before any
redemption. An unexpected returned principal is never installed; the host attempts
to revoke that returned credential and reports whether cleanup was confirmed.

Before redemption, persist the attempted invitation ID and a non-secret
replacement intent, then invalidate running requests on the old workspace. A lost enrollment response remains uncertain
across restart, and the last attempted invitation cannot be redeemed again. It
requires operator invite-status inspection and a new pairing invitation, never
automatic re-redemption. The UI destroys the old workspace and
its drafts/pending sends before starting replacement.

After a matching response, persist a separate keyring slot for the replacement,
then save the new credential there. The active slot still references the old
credential until the private metadata file atomically switches to the new slot.
An interrupted save can resume only from the staged slot, after the host verifies
its authenticated settings principal. Missing staged credentials require an
explicit clear-interrupted-pairing action and operator inspection/revocation before a new invitation. Clearing a staged
credential does not unpause the workspace or clear the attempted invitation ID.
Session-only connections remain session-only; interruption can lose that staged
credential and the UI explains this limitation.

After activation, retain the old slot as explicit cleanup work until its session
is revoked (or already invalid) and the keyring item is deleted. Persist revocation
confirmation before deletion so a crash between those steps can finish cleanup.
Failure cannot roll the new active slot back. Another replacement waits for this cleanup.
Removal retries cleanup and reports unconfirmed remote revocation separately
from local deletion. No secret or invitation is written to metadata or logs.

## Settings recovery

Profile/preferences are scoped to the selected community; connection settings are
device-local. Timezone suggestions come from authenticated, bounded search of the
service's installed PostgreSQL timezone names. Search returns at most 50 names;
the existing settings options tuple is unchanged and the server advertises the
additive timezones capability. Exact-name entry remains available for older servers.

Settings conflicts retain edits at their loaded revision and focus the affected
form's explanation. Reload requires confirmation before replacing unsaved edits
in either form. An inactive community does not take focus for a save result.

## Qualification and follow-up

The native three-machine test uses real HTTPS services and Linux Secret Service.
It checks successful replacement, wrong-account responses, authenticated staged
recovery, missing staged credentials, old-session revocation/deletion, temporary
storage, isolation and credential redaction. Restart scenarios construct the
persisted interruption states using real credentials; this is not a power-loss
simulation. Wide and 800x600 screenshots were inspected. See the task file for
exact outputs and checks.

## Recovery guidance

The desktop distinguishes unavailable services, locked keyrings, expired sessions,
changed identity, TLS errors, protocol mismatch and lost access. Expired remote
sessions lead to same-account recovery settings. Identity and TLS failures retain
the existing trust boundary. Connection feedback receives focus after recovery,
including when the message would otherwise be above the viewport.

Host-side per-origin Retry-After enforcement pauses requests, while a visible
client cooldown preserves current drafts. Delta-seconds from 0 through 86400 are supported;
missing/unsupported guidance falls back to 60 seconds. Active cooldowns are not
evicted to make room for arbitrary new origin inspections. The host uses monotonic
time and keeps the longest outstanding delay for an origin.

Cooldown state is process-local. Unsupported headers, including HTTP-date values,
use the fallback; this is not a persisted server rate-limit ledger.

Full accessibility and first-time participant trials remain in 023. Automated
focus, keyboard and recovery tests do not establish human usability.

## Final qualification notes

The local outage fixture now makes its stop job non-replaceable so concurrent
D-Bus activation cannot cancel the deliberate outage. An intermediate run also
disconnected during timezone search. Bounded request-failure diagnostics were
added; the complete rerun passed. The subsequent 023 investigation established
that the original collector could not replace Tauri's read-only invoke function.
A verified collector caught eight-second service timeouts, and direct timezone
catalog lookups took about twelve seconds in that VM. The startup catalog snapshot
and its qualification are tracked in [USABILITY.md](USABILITY.md).

The VM lacks an AT-SPI accessibility bus. Screenshot review found poor native
select contrast in dark mode, a generic error banner beside specific recovery
guidance, and a success notice that can outlive its state. These are recorded
for 023, along with human trials; this slice does not claim accessibility signoff.
