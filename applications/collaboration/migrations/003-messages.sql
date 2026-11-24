ALTER TABLE principals ALTER COLUMN account DROP NOT NULL;
ALTER TABLE principals ALTER COLUMN linux_uid DROP NOT NULL;
ALTER TABLE principals ADD CONSTRAINT principal_identity_shape CHECK (
    (kind = 'system' AND account IS NULL AND linux_uid IS NULL)
    OR (kind IN ('human','bot') AND account IS NOT NULL AND linux_uid IS NOT NULL)
);
INSERT INTO principals(id,kind,enabled)
VALUES ('00000000-0000-0000-0000-000000000002','system',TRUE);
ALTER TABLE conversations ADD COLUMN next_position BIGINT NOT NULL DEFAULT 1 CHECK(next_position > 0);
CREATE TABLE messages (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id),
    author_id TEXT NOT NULL REFERENCES principals(id),
    position BIGINT NOT NULL CHECK(position > 0),
    kind TEXT NOT NULL,
    payload_version INTEGER NOT NULL CHECK(payload_version > 0),
    payload JSONB,
    reply_to TEXT,
    revision BIGINT NOT NULL DEFAULT 1 CHECK(revision > 0),
    hidden BOOLEAN NOT NULL DEFAULT FALSE,
    created_at_ms BIGINT NOT NULL DEFAULT ((extract(epoch FROM clock_timestamp()) * 1000)::bigint),
    updated_at_ms BIGINT NOT NULL DEFAULT ((extract(epoch FROM clock_timestamp()) * 1000)::bigint),
    UNIQUE(conversation_id, position),
    UNIQUE(id, conversation_id),
    FOREIGN KEY(reply_to, conversation_id) REFERENCES messages(id, conversation_id),
    CHECK ((hidden AND payload IS NULL) OR (NOT hidden AND payload IS NOT NULL))
);
CREATE TABLE message_revisions (
    message_id TEXT NOT NULL REFERENCES messages(id),
    revision BIGINT NOT NULL,
    payload JSONB,
    hidden BOOLEAN NOT NULL,
    updated_at_ms BIGINT NOT NULL,
    PRIMARY KEY(message_id, revision)
);
CREATE TABLE message_requests (
    principal_id TEXT NOT NULL REFERENCES principals(id),
    request_key TEXT NOT NULL,
    request_hash BYTEA NOT NULL,
    message_id TEXT NOT NULL REFERENCES messages(id),
    PRIMARY KEY(principal_id, request_key)
);
