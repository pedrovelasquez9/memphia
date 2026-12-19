-- Leave old tasks unbound. The old lossy ID cannot prove a Git ref.
ALTER TABLE work_state ADD COLUMN branch_ref TEXT;
CREATE UNIQUE INDEX task_branch ON work_state(project_id,tree,branch_ref)
 WHERE branch_ref IS NOT NULL;
ALTER TABLE capture_item ADD COLUMN target INTEGER;
ALTER TABLE capture_item ADD COLUMN base INTEGER;
ALTER TABLE capture_item ADD COLUMN issue TEXT;
ALTER TABLE capture_item ADD COLUMN task TEXT;
ALTER TABLE capture_item ADD COLUMN task_version INTEGER;
CREATE TABLE discrepancy(
 project_id INTEGER NOT NULL REFERENCES project,
 target INTEGER, base INTEGER, reason TEXT NOT NULL,
 observed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
 FOREIGN KEY(target,base) REFERENCES activation ON DELETE CASCADE
) STRICT;
CREATE INDEX discrepancy_unit ON discrepancy(project_id,target);
CREATE TABLE reaffirmation(
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 last_seen TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, count INTEGER NOT NULL DEFAULT 1,
 PRIMARY KEY(knowledge_id,revision),
 FOREIGN KEY(knowledge_id,revision) REFERENCES activation ON DELETE CASCADE
) STRICT;
CREATE TABLE task_exception(
 project_id INTEGER NOT NULL, tree TEXT NOT NULL, task TEXT NOT NULL,
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 PRIMARY KEY(project_id,tree,task,knowledge_id),
 FOREIGN KEY(project_id,tree,task) REFERENCES work_state ON DELETE CASCADE,
 FOREIGN KEY(knowledge_id,revision) REFERENCES activation ON DELETE CASCADE
) STRICT;
CREATE TRIGGER end_exceptions AFTER UPDATE ON work_state
 WHEN NEW.progress IS NULL OR NEW.expires_at<=unixepoch() OR OLD.expires_at<=unixepoch()
 BEGIN DELETE FROM task_exception WHERE project_id=NEW.project_id AND tree=NEW.tree AND task=NEW.task; END;
PRAGMA user_version=11;
