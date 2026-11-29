CREATE TABLE node_identity (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
    node_id UUID NOT NULL UNIQUE,
    community_id UUID NOT NULL UNIQUE,
    CHECK (node_id <> community_id)
);
