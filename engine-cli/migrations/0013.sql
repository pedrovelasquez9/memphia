-- Messages of each chat that the agent has not reviewed yet. No text is kept.
-- muted is the folder where the person asked not to save, until the next message.
CREATE TABLE hook_review(
 session TEXT PRIMARY KEY,
 prompts INTEGER NOT NULL DEFAULT 0 CHECK(prompts>=0),
 decided INTEGER NOT NULL DEFAULT 0 CHECK(decided IN (0,1)),
 muted TEXT,
 touched INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT, WITHOUT ROWID;
PRAGMA user_version=13;
