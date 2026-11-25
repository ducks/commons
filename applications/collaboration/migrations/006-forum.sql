ALTER TABLE conversations ADD COLUMN closed BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE conversations ADD COLUMN topic_revision BIGINT NOT NULL DEFAULT 1 CHECK(topic_revision > 0);
ALTER TABLE conversations ADD CONSTRAINT topic_state_only CHECK(kind='topic' OR (NOT closed AND topic_revision=1));
