# Recovery (022)

022 is being qualified in two parts. Same-account device credential replacement
is implemented and qualified in `d048e55`. Distinct failure actions, Retry-After handling, supported
timezone selection and settings conflict/reload UX remain the next part; they are
not yet complete.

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

## Remaining settings work

The intended next part: profile/preferences are scoped to the selected community;
connection settings are device-local. Timezone suggestions will come from the authenticated service's
supported options. Save failures will stay beside the affected form, and reload
explicitly replaces unsaved edits.

## Qualification and follow-up

The native three-machine test uses real HTTPS services and Linux Secret Service.
It checks successful replacement, wrong-account responses, authenticated staged
recovery, missing staged credentials, old-session revocation/deletion, temporary
storage, isolation and credential redaction. Restart scenarios construct the
persisted interruption states using real credentials; this is not a power-loss
simulation. Wide and 800x600 screenshots were inspected. See the task file for
exact outputs and checks.

Continue on a new branch from main with actionable failures, cooldowns and
settings recovery. Put recovery feedback near its controls and restore focus:
global banners can be above the viewport after keyboard confirmation. The whole
022 acceptance list is not yet complete.

## Guidance and settings implementation (qualification pending)

The next branch adds distinct recovery actions and focused feedback, host-side
per-origin Retry-After enforcement plus a visible client cooldown, and bounded
service-backed timezone search. Delta-seconds from 0 through 86400 are supported;
missing/unsupported guidance falls back to 60 seconds. Active cooldowns are not
evicted to make room for arbitrary new origin inspections. The host uses monotonic
time and keeps the longest outstanding delay for an origin.

Settings conflicts retain edits at their loaded revision, focus the affected
form's explanation, and require confirmation before reload. Search returns at
most 50 installed PostgreSQL timezone names; the existing settings options tuple
is unchanged. The server advertises the additive timezones capability.
