CREATE TABLE import_hint(
 id INTEGER PRIMARY KEY,
 project_id INTEGER NOT NULL REFERENCES project,
 payload TEXT NOT NULL,
 UNIQUE(project_id,payload)
) STRICT;
PRAGMA user_version=12;
