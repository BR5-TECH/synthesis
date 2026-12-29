//! The schema of the file, step by step (MEM-FR-RHGJ).

/// MEM-FR-RHGJ: the steps that bring a file to the version of this build. The
/// version of a file is the count of its steps. A step never changes; a new
/// form of the schema is a new step.
pub(in crate::agent_memory) const STEPS: [&str; 4] = ["
CREATE TABLE entries (
    id TEXT PRIMARY KEY, scope TEXT NOT NULL, kind TEXT NOT NULL,
    title TEXT NOT NULL, body TEXT NOT NULL, status TEXT NOT NULL,
    superseded_by TEXT, sources TEXT NOT NULL, discussion_id TEXT,
    expires_at TEXT, pinned INTEGER NOT NULL, created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL, confirmed_at TEXT NOT NULL, used_at TEXT NOT NULL
);
CREATE VIRTUAL TABLE entry_words USING fts5(id UNINDEXED, title, body, tokenize = 'porter unicode61');
INSERT INTO entry_words(entry_words, rank) VALUES('secure-delete', 1);
CREATE TABLE vectors (entry_id TEXT PRIMARY KEY, model TEXT NOT NULL, embedding BLOB NOT NULL);
CREATE TABLE events (
    seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, at TEXT NOT NULL,
    entry_id TEXT NOT NULL, discussion_id TEXT, event TEXT NOT NULL
);
CREATE INDEX events_entry ON events (entry_id);
CREATE INDEX events_discussion ON events (discussion_id);
CREATE TABLE episodes (
    seq INTEGER PRIMARY KEY, discussion_id TEXT NOT NULL, subject TEXT NOT NULL,
    agent TEXT NOT NULL, at TEXT NOT NULL, request TEXT NOT NULL, answer TEXT NOT NULL
);
CREATE INDEX episodes_discussion ON episodes (discussion_id);
CREATE VIRTUAL TABLE episode_words USING fts5(text, tokenize = 'porter unicode61');
INSERT INTO episode_words(episode_words, rank) VALUES('secure-delete', 1);
CREATE TABLE reviews (discussion_id TEXT PRIMARY KEY, mark TEXT NOT NULL);
", "
-- MEM-FR-OYKK, MEM-FR-BKNM: each record gets an owner. An empty owner is the
-- default agent of a file that no installation claimed yet.
ALTER TABLE entries ADD COLUMN owner TEXT NOT NULL DEFAULT '';
ALTER TABLE events ADD COLUMN owner TEXT NOT NULL DEFAULT '';
ALTER TABLE episodes ADD COLUMN owner TEXT NOT NULL DEFAULT '';
CREATE INDEX entries_owner ON entries (owner, status);
DROP INDEX events_entry;
DROP INDEX events_discussion;
DROP INDEX episodes_discussion;
CREATE INDEX events_entry ON events (owner, entry_id);
CREATE INDEX events_discussion ON events (owner, discussion_id);
CREATE INDEX episodes_discussion ON episodes (owner, discussion_id);
CREATE TABLE owned_reviews (
    owner TEXT NOT NULL, discussion_id TEXT NOT NULL, mark TEXT NOT NULL,
    PRIMARY KEY (owner, discussion_id)
);
INSERT INTO owned_reviews SELECT '', discussion_id, mark FROM reviews;
DROP TABLE reviews;
ALTER TABLE owned_reviews RENAME TO reviews;
DELETE FROM episode_words
    WHERE rowid IN (SELECT seq FROM episodes WHERE lower(agent) <> 'gerald');
DELETE FROM episodes WHERE lower(agent) <> 'gerald';
CREATE TABLE default_owner (identity TEXT NOT NULL);
INSERT INTO default_owner VALUES ('');
", "
-- DRM-FR-CCSJ, MEM-FR-YAFS: the dreams, and what the author took back.
ALTER TABLE episodes ADD COLUMN topic_id TEXT;
ALTER TABLE events ADD COLUMN dream_id TEXT;
CREATE INDEX events_dream ON events (owner, dream_id);
CREATE TABLE dreams (
    seq INTEGER PRIMARY KEY, owner TEXT NOT NULL, id TEXT NOT NULL, record TEXT NOT NULL
);
CREATE INDEX dreams_owner ON dreams (owner);
CREATE TABLE dream_plans (owner TEXT PRIMARY KEY, plan TEXT NOT NULL);
CREATE TABLE taken_back (
    seq INTEGER PRIMARY KEY, owner TEXT NOT NULL, at TEXT NOT NULL,
    title TEXT NOT NULL, body TEXT NOT NULL
);
CREATE INDEX taken_back_owner ON taken_back (owner);
", "
-- MEM-FR-VPLM to MEM-FR-WZXS, MEM-FR-RNVR: who stands behind an entry, and what an
-- import wrote.
ALTER TABLE entries ADD COLUMN more TEXT NOT NULL DEFAULT '{}';
ALTER TABLE events ADD COLUMN import_id TEXT;
CREATE INDEX events_import ON events (owner, import_id);
-- MEM-FR-SQGB: the last event that wrote an entry says who its writer is. The author has
-- no identity in such an event. An empty id is the owner that no installation claimed yet.
CREATE TEMP TABLE wrote AS
    SELECT e.id AS id, e.confirmed_at AS confirmed_at,
           COALESCE(v.at, e.created_at) AS at,
           json_object('kind', 'agent', 'id', e.owner, 'name', 'Gerald') AS agent,
           COALESCE(json_extract(v.event, '$.cause'), 'agent') AS cause
    FROM entries e LEFT JOIN events v ON v.seq = (
        SELECT max(w.seq) FROM events w
        WHERE w.owner = e.owner AND w.entry_id = e.id
          AND json_valid(w.event)
          AND json_extract(w.event, '$.change') IN ('added', 'revised')
    );
UPDATE entries SET more = (
    SELECT json_object(
        'writer', json_object(
            'actor', json(CASE cause
                WHEN 'author' THEN NULL
                WHEN 'application' THEN
                    json_object('kind', 'application', 'id', 'synthesis', 'name', 'Synthesis')
                ELSE agent END),
            'at', at),
        'checks', json(CASE WHEN confirmed_at > at
            THEN json_array(json_object('actor', json(agent), 'at', confirmed_at))
            ELSE '[]' END))
    FROM wrote WHERE wrote.id = entries.id
);
DROP TABLE wrote;
"];
