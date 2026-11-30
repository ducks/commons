ALTER TABLE principals ADD COLUMN identity_mode TEXT NOT NULL DEFAULT 'local';
UPDATE principals SET identity_mode='system' WHERE kind='system';
ALTER TABLE principals DROP CONSTRAINT principal_identity_shape;
ALTER TABLE principals ADD CONSTRAINT principal_identity_shape CHECK (
    (identity_mode='system' AND kind='system' AND account IS NULL AND linux_uid IS NULL)
    OR (identity_mode='local' AND kind IN ('human','bot') AND account IS NOT NULL AND linux_uid IS NOT NULL)
    OR (identity_mode='remote' AND kind='human' AND account IS NULL AND linux_uid IS NULL)
);
CREATE TABLE remote_invites (
    id TEXT PRIMARY KEY,
    secret_hash BYTEA NOT NULL UNIQUE CHECK(octet_length(secret_hash)=32),
    target_principal TEXT REFERENCES principals(id),
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_principal TEXT REFERENCES principals(id),
    consumed_session TEXT,
    revoked BOOLEAN NOT NULL DEFAULT FALSE,
    CHECK ((consumed_principal IS NULL) = (consumed_session IS NULL))
);
CREATE TABLE remote_invite_grants (
    invite_id TEXT NOT NULL REFERENCES remote_invites(id) ON DELETE CASCADE,
    scope_id TEXT NOT NULL REFERENCES access_scopes(id),
    role TEXT NOT NULL CHECK(role IN ('member','moderator')),
    PRIMARY KEY(invite_id,scope_id)
);
CREATE TABLE remote_sessions (
    id TEXT PRIMARY KEY,
    principal_id TEXT NOT NULL REFERENCES principals(id),
    secret_hash BYTEA NOT NULL UNIQUE CHECK(octet_length(secret_hash)=32),
    device_label TEXT NOT NULL CHECK(octet_length(device_label) BETWEEN 1 AND 100),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked BOOLEAN NOT NULL DEFAULT FALSE
);
CREATE INDEX remote_sessions_principal ON remote_sessions(principal_id);
