CREATE TABLE message_mentions (
    message_id TEXT NOT NULL REFERENCES messages(id),
    principal_id TEXT NOT NULL REFERENCES principals(id),
    PRIMARY KEY(message_id,principal_id)
);
CREATE INDEX message_mentions_recipient ON message_mentions(principal_id,message_id);
CREATE INDEX messages_unread ON messages(conversation_id,position)
WHERE NOT hidden AND kind IN ('user','bot');
