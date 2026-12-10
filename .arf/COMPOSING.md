# Composing (021)

Drafts live only in each community workspace's memory. Keys include connection,
principal, conversation (or forum space for a new topic), and compose kind.
Each workspace accepts at most 32 saved entries, 64 KiB serialized UTF-8 per
entry and 256 KiB total. Active fields have finite input limits. Saving beyond a
limit blocks navigation with an explanation; there is no silent eviction.
Connection removal, authorization loss, ordinary disconnect and process exit
clear ordinary drafts. Nothing is written to browser storage or disk.

New-message and edit text remain separate. Entering an edit preserves the new
message; cancelling or accepting the edit returns to it. Revision conflicts keep
the edit and offer explicit reload or discard. New-topic fields are keyed to the
forum space. Returning to a conversation reauthorizes before restoring a draft.

Only an uncertain send retains its original payload and idempotency key through
a transient outage. A workspace has at most one pending attempt, either a message or a
topic. Other new sends wait for it to be confirmed. These records carry the original principal and cannot be replaced by a
new send. Retry reauthorizes and sends that same payload/key. Confirming a retry
does not clear unrelated newer text. A rejected retry retains the record because
that rejection alone cannot establish the original attempt's outcome. Access or credential loss clears pending
records. An edit has no idempotency key: after an unknown outcome, explicitly
reload its saved revision before deciding whether to edit again.

Reply composition fetches the referenced message through the existing authorized
API, never trusting an old body. Previews contain at most 240 characters and an
author label. Refresh revalidates the reference; hidden, unsupported and missing
references show unavailable. Timeline previews use only the current authorized
window, with an unavailable label for references outside it. This adds at most
one message and one profile request per composer preview refresh to 020's budget;
there is no unbounded ancestor traversal.

Ctrl+Enter submits, Enter remains a newline. IME composition and keycode 229 never
submit. Send state is next to the composer; uncertain records have their own
retry panel. Hide, draft discard and connection removal require explicit
confirmation and promise no undo. Process exit still loses drafts; the UI states
this limitation rather than promising native-window close interception.
