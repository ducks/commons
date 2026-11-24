CREATE TABLE delivery_config (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK(singleton),
    cursor_key BYTEA NOT NULL CHECK(octet_length(cursor_key)=32),
    retention BIGINT NOT NULL CHECK(retention > 0)
);
CREATE TABLE delivery_streams (
    principal_id TEXT PRIMARY KEY REFERENCES principals(id),
    sequence BIGINT NOT NULL DEFAULT 0 CHECK(sequence >= 0),
    floor BIGINT NOT NULL DEFAULT 0 CHECK(floor >= 0 AND floor <= sequence)
);
CREATE TABLE delivery_events (
    principal_id TEXT NOT NULL REFERENCES delivery_streams(principal_id),
    sequence BIGINT NOT NULL CHECK(sequence > 0),
    kind TEXT NOT NULL CHECK(kind IN ('scope_changed','conversation_changed','message_changed','access_lost','read_changed')),
    scope_id TEXT NOT NULL REFERENCES access_scopes(id),
    conversation_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    PRIMARY KEY(principal_id, sequence)
);
CREATE TABLE read_positions (
    principal_id TEXT NOT NULL REFERENCES principals(id),
    conversation_id TEXT NOT NULL REFERENCES conversations(id),
    position BIGINT NOT NULL CHECK(position >= 0),
    PRIMARY KEY(principal_id,conversation_id)
);

-- Fan-out stays in PostgreSQL; the daemon never materializes a member list.
CREATE FUNCTION commons_emit(p_scope TEXT, p_conversation TEXT, p_message TEXT, p_kind TEXT, p_recipient TEXT)
RETURNS VOID LANGUAGE plpgsql AS $$
DECLARE keep BIGINT;
BEGIN
    SELECT retention INTO STRICT keep FROM delivery_config;
    WITH recipients AS (
        SELECT principal_id FROM memberships WHERE scope_id=p_scope AND p_recipient IS NULL
        UNION SELECT p_recipient WHERE p_recipient IS NOT NULL
    ), allocated AS (
        INSERT INTO delivery_streams(principal_id,sequence)
        SELECT principal_id,1 FROM recipients ORDER BY principal_id
        ON CONFLICT(principal_id) DO UPDATE SET sequence=delivery_streams.sequence+1
        RETURNING principal_id,sequence
    )
    INSERT INTO delivery_events SELECT principal_id,sequence,p_kind,p_scope,p_conversation,p_message FROM allocated;

    UPDATE delivery_streams SET floor=GREATEST(floor,sequence-keep)
    WHERE (p_recipient IS NOT NULL AND principal_id=p_recipient)
       OR (p_recipient IS NULL AND principal_id IN (SELECT principal_id FROM memberships WHERE scope_id=p_scope));
    DELETE FROM delivery_events e USING delivery_streams s
    WHERE e.principal_id=s.principal_id AND e.sequence<=s.floor
      AND ((p_recipient IS NOT NULL AND s.principal_id=p_recipient)
        OR (p_recipient IS NULL AND s.principal_id IN (SELECT principal_id FROM memberships WHERE scope_id=p_scope)));
END;
$$;
