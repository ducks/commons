# Bounded message windows (020)

Add `GetMessageWindow` on authenticated D-Bus and `message_window` on the
existing HTTPS operations endpoint. Discovery advertises `message_windows`.
This is additive to protocol 1; existing forward-cursor APIs remain unchanged.
New desktops require this capability for remote message navigation.

Input: conversation ID, direction (`latest`, `before`, `after`) and unsigned
position anchor. `latest` requires anchor zero. `before` excludes the anchor;
`after` excludes it, with zero selecting the beginning. Positions must fit a
signed database bigint. No caller identity, author or read marker is accepted.

Output: chronological sanitized message envelopes plus `has_older` and
`has_newer`. A window has at most 20 entries, further capped by the configured
service page limit and, over HTTPS, the network message/response-size limit.
Use the existing (conversation_id, position) index, bounded LIMIT queries and
indexed existence checks, never OFFSET or a scan to reach the tail. Authorize
membership before fetching content, retain the scope lock through sanitization,
and revalidate the caller/session at transaction completion as existing reads do.

Opening chat selects latest. Opening a forum topic selects its beginning.
Older/newer use displayed boundary positions. Latest explicitly resumes following
the tail; browsing or restoring an older page retains its lower boundary during
refresh. No window query marks anything read. Explicit marking submits only the
last displayed position, retaining the existing monotonic read-marker semantics.
The UI explicitly explains that this also marks earlier history read; it never
advances beyond the displayed boundary.

Request budget per conversation open: one authorized conversation lookup, one
window query, at most 20 distinct author lookups and one preferences lookup, plus
one topic lookup for forum. Maximum 23 service calls for chat, 24 for forum,
independent of history length; pagination uses at most 22. Remote calls retain
identity discovery before each authenticated operation, so these bounds are 46,
48 and 44 HTTPS requests respectively. This excludes independently scheduled
background synchronization and sidebar refresh. Small configured page limits
return smaller windows without a client-side fill loop.

Tab restoration stores IDs and window boundaries only, never stale bodies.
Returning from a hidden community first checks authorization and refreshes the
selected window before displaying it. Access loss clears saved locations along
with private views. List back stacks are bounded to 100 positions per list;
First remains available if a deeper journey exceeds that bound. Locations are
process-local, scoped to the connection/account and cleared on reconnect.
Draft preservation within a community remains slice 021.

Qualification: seed a large real PostgreSQL history, exercise latest/both edges,
small server limits, sanitization and membership loss, and inspect the native
host call count while opening it. Native journeys cover returning locations,
list back paths, explicit read markers, themes and two isolated communities.
