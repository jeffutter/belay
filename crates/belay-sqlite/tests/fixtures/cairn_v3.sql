
CREATE TABLE embeds (
    artifact_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    target_id TEXT NOT NULL,
    target_revision INTEGER NOT NULL,
    pinned INTEGER NOT NULL,
    PRIMARY KEY (artifact_id, revision, ordinal),
    FOREIGN KEY (artifact_id, revision) REFERENCES revisions(artifact_id, number) ON DELETE CASCADE
);
