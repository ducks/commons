# Recovery (022)

022 is being qualified in two parts. This branch implements same-account device
credential replacement. Distinct failure actions, Retry-After handling, supported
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
