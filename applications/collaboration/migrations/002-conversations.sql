CREATE TABLE access_scopes (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('channel', 'space')),
    title TEXT NOT NULL CHECK (octet_length(title) BETWEEN 1 AND 200),
    UNIQUE (id, kind)
);
CREATE TABLE memberships (
    scope_id TEXT NOT NULL REFERENCES access_scopes(id),
    principal_id TEXT NOT NULL REFERENCES principals(id),
    role TEXT NOT NULL CHECK (role IN ('owner', 'moderator', 'member')),
    PRIMARY KEY (scope_id, principal_id)
);
CREATE INDEX memberships_by_principal ON memberships(principal_id, scope_id);
CREATE UNIQUE INDEX one_owner_per_scope ON memberships(scope_id) WHERE role='owner';
CREATE TABLE conversations (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('channel', 'topic')),
    scope_id TEXT NOT NULL,
    scope_kind TEXT NOT NULL,
    title TEXT NOT NULL CHECK (octet_length(title) BETWEEN 1 AND 200),
    FOREIGN KEY (scope_id, scope_kind) REFERENCES access_scopes(id, kind),
    CHECK ((kind='channel' AND scope_kind='channel' AND id=scope_id)
        OR (kind='topic' AND scope_kind='space'))
);
CREATE UNIQUE INDEX one_channel_per_scope ON conversations(scope_id) WHERE kind='channel';
CREATE INDEX conversations_by_scope ON conversations(scope_id, id);
