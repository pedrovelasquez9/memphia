CREATE TABLE memory(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 project_id INTEGER NOT NULL REFERENCES project,
 scope TEXT NOT NULL CHECK(scope IN ('project','dir','file')),
 path TEXT NOT NULL CHECK((scope='project')=(path='')),
 body TEXT NOT NULL CHECK(length(body) BETWEEN 1 AND 400),
 author TEXT NOT NULL, origin TEXT NOT NULL,
 created_at INTEGER NOT NULL DEFAULT (unixepoch()),
 renewed_at INTEGER NOT NULL DEFAULT (unixepoch()),
 expires_at INTEGER NOT NULL,
 UNIQUE(project_id,scope,path,body)
);
CREATE TABLE memory_fragment(
 memory_id INTEGER NOT NULL REFERENCES memory ON DELETE CASCADE,
 path TEXT NOT NULL CHECK(length(path)>0),
 literal TEXT NOT NULL CHECK(length(literal) BETWEEN 1 AND 400),
 PRIMARY KEY(memory_id,path,literal)
);
-- No reference to memory: the ID must outlive a deletion so it can be withdrawn.
CREATE TABLE hook_memory(
 epoch INTEGER NOT NULL REFERENCES hook_epoch ON DELETE CASCADE,
 agent TEXT NOT NULL, memory_id INTEGER NOT NULL,
 PRIMARY KEY(epoch,agent,memory_id)
);
ALTER TABLE hook_epoch ADD COLUMN edited INTEGER NOT NULL DEFAULT 0 CHECK(edited IN (0,1));
ALTER TABLE hook_epoch ADD COLUMN reminded INTEGER NOT NULL DEFAULT 0 CHECK(reminded IN (0,1));
PRAGMA user_version=6;
