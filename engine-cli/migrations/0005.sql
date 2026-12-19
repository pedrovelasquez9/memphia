-- Conservar el contador tras expirar impide reutilizar una versión antigua.
CREATE TABLE work_state(
 project_id INTEGER NOT NULL REFERENCES project,
 tree TEXT NOT NULL,
 task TEXT NOT NULL CHECK(length(task) BETWEEN 1 AND 96),
 version INTEGER NOT NULL CHECK(version>0),
 author TEXT,
 updated_at INTEGER NOT NULL,
 expires_at INTEGER NOT NULL,
 ttl_days INTEGER NOT NULL CHECK(ttl_days BETWEEN 1 AND 365),
 base_commit TEXT,
 progress TEXT,
 fingerprints TEXT,
 CHECK((progress IS NULL AND fingerprints IS NULL AND author IS NULL AND base_commit IS NULL)
    OR (progress IS NOT NULL AND fingerprints IS NOT NULL AND author IS NOT NULL)),
 PRIMARY KEY(project_id,tree,task)
);
CREATE INDEX work_expiry ON work_state(project_id,expires_at) WHERE progress IS NOT NULL;
PRAGMA user_version=5;
