# Commons HTTPS API

The optional HTTP adapter runs inside Collaboration and uses the same sessions,
permissions and transactions as local D-Bus calls. nginx terminates TLS. The
native desktop supports both local D-Bus and saved HTTPS connections; see
the [desktop guide](../desktop/README.md).
There is no server-to-server federation or remote Documents API.

## Enable on NixOS

For a complete installation, see [INSTALL.md](../../INSTALL.md). Set
`network.enableACME = true` instead of certificate/key paths to use NixOS-managed
HTTP-01 issuance and renewal. Configure `security.acme.acceptTerms` and a contact
email separately. ACME mode opens port 80 for challenges and HTTPS redirects,
alongside port 443; runtime certificate paths and ACME are mutually exclusive.

For externally managed certificates:

```nix
services.commons.collaboration = {
  enable = true;
  network = {
    enable = true;
    hostName = "community.example.org";
    certificateFile = "/var/lib/commons-tls/fullchain.pem";
    keyFile = "/var/lib/commons-tls/key.pem";
  };
};
```

Provision a valid certificate and private key at those runtime paths before
starting nginx. Manage renewal with your existing certificate tooling and reload
nginx after renewal. The nginx service user must be able to traverse the directory
and read both files. For the default NixOS nginx account, use root:nginx ownership,
0750 on the directory and 0640 on the PEM files; preserve this access on renewal.
Never make the private key world-readable or embed it in a Nix expression.
The module starts Collaboration at boot, configures nginx on HTTPS port 443, and
opens that firewall port. This manual mode does not open port 80 or provision ACME.
The upstream binds only 127.0.0.1 (default port 4891); it is not a public plaintext
API. Without network.enable the service remains D-Bus-only and gains no IP socket
families in its systemd sandbox.

Outside NixOS, `--http-listen 127.0.0.1:4891` enables the adapter behind your TLS
proxy. Non-loopback addresses and port zero are rejected. The process still runs
as its dedicated Linux account and uses local PostgreSQL. Do not forward this
upstream through an unauthenticated plaintext public proxy. Clients must validate
TLS certificates, pin the accepted node/community IDs, and reject identity changes.

## Wire contract

The checked [OpenAPI 3.1 document](api/openapi.json) is generated from Rust request
and response types with `make openapi`. A test detects drift and broken schema
references. `commons-openapi` prints the document. The protocol version is 1;
node IDs, community IDs and principal IDs are distinct concepts.

| Route | Authentication | Result |
|---|---|---|
| GET /v1/node | None | Node/community IDs, implemented capabilities, effective limits |
| POST /v1/enroll | Single-use invite in JSON body | New member or paired device session |
| POST /v1/operations | Authorization: Bearer SESSION | Typed community operation response |
| DELETE /v1/session | Authorization: Bearer SESSION | Revoke this device, HTTP 204 |

Enrollment sends node_id, community_id, secret and device_label. Use root-only
`commonsctl issue-invite` / pairing administration from [REMOTE.md](REMOTE.md).
Enrollment never accepts a principal/UID/author override. Device session secrets
are returned once, hashed at rest and checked on every operation. Lost enrollment
responses use the documented invite-status/pairing recovery, not replay.

Operation bodies are strict tagged JSON, for example:

```json
{"op":"chats","cursor":"","limit":1}
```

The response preserves the tag and has a typed result:

```json
{"op":"chats","result":{"items":[],"next_cursor":""}}
```

The contract includes chat/forum reads and writes, read state, profiles/settings,
mute/notification policy, presence/typing, and membership operations allowed by
the caller's scope role. It excludes root administration, OS account manipulation,
bot/system author overrides and arbitrary service calls. Empty operations still
reject unknown fields. Unknown JSON fields, duplicate fields and malformed bodies
are rejected without echoing them. Only uncompressed application/json is accepted.

Native clients use bearer authentication in the Authorization header. Cookies,
Origin headers and URL query parameters are rejected. There is no permissive
CORS configuration, browser login or redirect flow. Forwarded identity/IP headers
are not trusted for identity or rate-limit exemptions. Discovery contains no
members, message bodies, account names or UIDs. All application responses use
Cache-Control: no-store and X-Content-Type-Options: nosniff; nginx access logging
is disabled for this vhost. Credentials, request bodies and headers are not logged
by the adapter. Operator-installed middleware must preserve that policy.

Errors have a stable code and a redacted message. Invalid/expired/revoked sessions
return 401 with a Bearer challenge; inaccessible content returns 403. Conflicts,
closed topics, resync and configured domain capacity return 409. Invalid input or
cursors return 400, oversized bodies 413, unsupported media 415, node rate limits
429 (Retry-After: 60), unavailable/concurrency saturation 503 and request deadlines
504. Malformed HTTP framing or connection deadlines may close the connection;
not every transport/parser failure can provide a JSON response.

## Delivery, retry and bounds

Call begin before rebuilding authorized state, then changes with its cursor to
catch up. Poll bounded pages and fetch referenced resources through ordinary
authorized operations. Resync_required means begin again and rebuild. Old cursors
and known object IDs are not access grants. Presence is optional and separate
from content/read progress. The API does not mark a page read automatically.

A timeout or disconnected response does not prove a mutation failed. Retain the
original key and payload for send/open_topic retries; the existing idempotency
rules return the accepted result without duplication. Edits/settings use expected
revisions and require explicit reload after conflict. Do not generate a new send
key merely because the connection failed.

Options under services.commons.collaboration.network have matching daemon
`--http-*` flags (see --help):

| Option | Default | Meaning |
|---|---:|---|
| maxRequestBytes | 1048576 | Uncompressed JSON body cap |
| maxResponseBytes | 8388608 | Serialized response budget |
| maxPageSize | 100 | Additional HTTP page ceiling |
| timeoutSeconds | 10 | Header read and whole request/operation deadline |
| maxConnections | 128 | Accepted loopback HTTP connections |
| maxConcurrentRequests | 32 | Active requests; excess requests fail immediately |
| requestsPerMinute | 6000 | Node-wide fixed 60-second window |
| enrollmentsPerMinute | 60 | Additional node-wide enrollment-attempt window |

Limits apply before accepting application work. Effective pages also honor the
service's own page/event caps. Message page sizes conservatively reserve space
for both JSON escaping layers and metadata before database fetch; limits are
advertised in discovery. Raising maxMessageBytes may require raising the HTTP
response budget: it must fit twelve times maxMessageBytes plus 16384 bytes.
A final serialization-size check remains a backstop. Pagination limits are
positive and must not exceed the advertised effective cap.

Rate limits count all application requests, including invalid authentication.
They are global fixed windows, not per-IP/per-user quotas; forwarding headers
cannot evade them. Windows reset on service restart and may allow bursts across
a window boundary. nginx's own TLS/front-connection limits remain separate from
these upstream bounds. The backend accepts at most 32 headers in a 16-KiB parser
buffer, serves one request per connection, and closes a connection after the
request deadline plus five seconds, bounding slow response readers as well.

## Validation

`make gateway-vm-test` boots real NixOS/PostgreSQL/nginx and uses Python's verified
TLS client. It checks the checked OpenAPI artifact against the Rust generator and
validates real requests/responses against its schemas. Scenarios include two
remote members, chat/forum/settings, permission and session revocation, restart,
oversized/malformed/spoofed requests, connection/rate/concurrency bounds and an
actual delayed insert followed by timeout/retry. Test secrets are generated in
the VM; no production credentials are needed.

This proves the API boundary. Packaged desktop connections are implemented in
slice 013; the broader server-plus-two-client demonstration remains 014. No new database schema is needed
for this adapter; schema 9 and the local CLI/D-Bus interface remain supported.

## Positional message windows

Protocol 1 discovery now advertises `message_windows`. The additive
`message_window` operation accepts `id`, `direction` (`latest`, `before`, `after`)
and an unsigned `anchor` that must fit PostgreSQL bigint. Latest requires zero;
before/after exclude the anchor, and after zero starts at the beginning.

The result contains chronological sanitized `items`, `has_older`, and
`has_newer`. It returns at most 20 messages, capped further by service and network
message-page/response limits. Empty results have both flags false. Queries use
the conversation/position index and perform ordinary membership and final session
checks. Reading does not modify read state. Existing cursor pagination is unchanged.
The matching local D-Bus method is `GetMessageWindow(MessageWindowQuery)`.

New desktop message navigation requires this capability; an older server produces
an explicit update-required state. See [.arf/MESSAGE-WINDOWS.md](../../.arf/MESSAGE-WINDOWS.md)
for client request budgets and restoration behavior.

### Timezone discovery

The `timezones` capability advertises the authenticated
`{"op":"timezones","search":"new_york"}` operation. It returns up to 50 installed
PostgreSQL timezone names matching a case-insensitive literal substring. Search
is limited to 100 UTF-8 bytes without control characters. Clients can retain the
current zone or enter an exact name when a server lacks this capability.
