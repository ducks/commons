CREATE TABLE user_settings (
    principal_id TEXT PRIMARY KEY REFERENCES principals(id),
    revision BIGINT NOT NULL DEFAULT 1 CHECK(revision > 0),
    display_name TEXT NOT NULL CHECK(octet_length(display_name) BETWEEN 1 AND 80),
    avatar TEXT NOT NULL DEFAULT 'circle' CHECK(avatar IN ('circle','square','triangle','diamond')),
    timezone TEXT NOT NULL DEFAULT 'UTC',
    theme TEXT NOT NULL DEFAULT 'system' CHECK(theme IN ('system','light','dark')),
    notification_level TEXT NOT NULL DEFAULT 'all' CHECK(notification_level IN ('all','mentions','none'))
);
CREATE TABLE conversation_preferences (
    principal_id TEXT NOT NULL REFERENCES principals(id),
    conversation_id TEXT NOT NULL REFERENCES conversations(id),
    revision BIGINT NOT NULL DEFAULT 1 CHECK(revision > 0),
    muted BOOLEAN NOT NULL DEFAULT FALSE,
    PRIMARY KEY(principal_id,conversation_id)
);
ALTER TABLE delivery_events ALTER COLUMN scope_id DROP NOT NULL;
ALTER TABLE delivery_events DROP CONSTRAINT delivery_events_kind_check;
ALTER TABLE delivery_events ADD CONSTRAINT delivery_events_kind_check CHECK(kind IN (
    'scope_changed','conversation_changed','message_changed','access_lost','read_changed','settings_changed'
));
ALTER TABLE delivery_events ADD CONSTRAINT personal_event_shape CHECK(
    scope_id IS NOT NULL OR (kind='settings_changed' AND conversation_id='' AND message_id='')
);
