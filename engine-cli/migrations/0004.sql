-- Una época es compartida por los agentes de una sesión y un worktree.
CREATE TABLE hook_epoch(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 project_id INTEGER NOT NULL REFERENCES project,
 tree TEXT NOT NULL, session TEXT NOT NULL,
 touched INTEGER NOT NULL DEFAULT (unixepoch()),
 UNIQUE(project_id,tree,session)
);
CREATE TABLE hook_event(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 epoch INTEGER NOT NULL REFERENCES hook_epoch ON DELETE CASCADE,
 agent TEXT NOT NULL, name TEXT NOT NULL
);
ALTER TABLE delivery ADD COLUMN event_id INTEGER REFERENCES hook_event ON DELETE CASCADE;
ALTER TABLE delivery ADD COLUMN validity TEXT;
CREATE INDEX delivered_event ON delivery(event_id);
CREATE INDEX delivered_revision ON delivery(knowledge_id,revision);
CREATE INDEX events_by_agent ON hook_event(epoch,agent,id);

-- Al olvidar la unidad se purga delivery. Se conserva solo el ID para poder retirarla.
CREATE TABLE hook_last(
 epoch INTEGER NOT NULL REFERENCES hook_epoch ON DELETE CASCADE,
 agent TEXT NOT NULL, unit INTEGER NOT NULL,
 delivery_id INTEGER REFERENCES delivery ON DELETE SET NULL,
 PRIMARY KEY(epoch,agent,unit)
);
CREATE INDEX latest_delivery ON hook_last(delivery_id);
CREATE TABLE hook_withdrawal(
 event_id INTEGER NOT NULL REFERENCES hook_event ON DELETE CASCADE,
 unit INTEGER NOT NULL, PRIMARY KEY(event_id,unit)
);
PRAGMA user_version=4;
