CREATE TABLE principals (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('human', 'bot', 'system')),
    account TEXT NOT NULL UNIQUE,
    linux_uid BIGINT NOT NULL UNIQUE CHECK (linux_uid BETWEEN 1 AND 4294967295),
    enabled BOOLEAN NOT NULL DEFAULT TRUE
);
CREATE TABLE identity_reservations (
    uid BIGINT NOT NULL,
    account TEXT NOT NULL,
    principal_id TEXT NOT NULL REFERENCES principals(id),
    PRIMARY KEY (uid, account)
);
