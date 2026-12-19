CREATE TABLE project(id INTEGER PRIMARY KEY AUTOINCREMENT);
CREATE TABLE project_location(
 common_dir TEXT PRIMARY KEY NOT NULL,
 project_id INTEGER NOT NULL REFERENCES project
);
CREATE TABLE knowledge(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 project_id INTEGER NOT NULL REFERENCES project
);
CREATE INDEX by_project ON knowledge(project_id);
CREATE TABLE knowledge_revision(
 knowledge_id INTEGER NOT NULL REFERENCES knowledge,
 revision INTEGER NOT NULL CHECK(revision>0),
 base INTEGER,
 kind TEXT NOT NULL CHECK(kind='constraint'),
 force TEXT NOT NULL CHECK(force IN ('must','should')),
 body TEXT NOT NULL CHECK(length(body) BETWEEN 1 AND 400),
 justification TEXT,
 origin TEXT NOT NULL DEFAULT 'cli',
 state TEXT NOT NULL DEFAULT 'proposal' CHECK(state IN ('proposal','active')),
 PRIMARY KEY(knowledge_id,revision),
 FOREIGN KEY(knowledge_id,base) REFERENCES knowledge_revision
);
CREATE UNIQUE INDEX one_active ON knowledge_revision(knowledge_id) WHERE state='active';
CREATE TABLE revision_binding(
 knowledge_id INTEGER NOT NULL,
 revision INTEGER NOT NULL,
 scope TEXT NOT NULL CHECK(scope IN ('project','dir','file')),
 path TEXT NOT NULL CHECK((scope='project')=(path='')),
 PRIMARY KEY(knowledge_id,revision,scope,path),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision
);
CREATE TABLE approval(
 knowledge_id INTEGER NOT NULL,
 revision INTEGER NOT NULL,
 actor TEXT NOT NULL,
 approved_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
 PRIMARY KEY(knowledge_id,revision),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision
);
CREATE TRIGGER propose BEFORE INSERT ON knowledge_revision WHEN NEW.state!='proposal'
BEGIN SELECT RAISE(ABORT,'proposal required'); END;
CREATE TRIGGER activate BEFORE UPDATE OF state ON knowledge_revision
WHEN NEW.state='active' AND NOT EXISTS(
 SELECT 1 FROM approval JOIN revision_binding USING(knowledge_id,revision)
 WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approval and binding required'); END;
CREATE TRIGGER lock_revision BEFORE UPDATE OF knowledge_id,revision,base,kind,force,body,justification,origin ON knowledge_revision
BEGIN SELECT RAISE(ABORT,'immutable revision'); END;
CREATE TRIGGER lock_binding BEFORE INSERT ON revision_binding WHEN EXISTS(
 SELECT 1 FROM approval WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approved revision'); END;
CREATE TRIGGER no_rebind BEFORE UPDATE ON revision_binding BEGIN SELECT RAISE(ABORT,'immutable binding'); END;
CREATE TRIGGER no_unbind BEFORE DELETE ON revision_binding BEGIN SELECT RAISE(ABORT,'immutable binding'); END;
CREATE TRIGGER no_reapprove BEFORE UPDATE ON approval BEGIN SELECT RAISE(ABORT,'immutable approval'); END;
CREATE TRIGGER no_unapprove BEFORE DELETE ON approval BEGIN SELECT RAISE(ABORT,'immutable approval'); END;
CREATE TRIGGER no_transfer BEFORE UPDATE ON knowledge BEGIN SELECT RAISE(ABORT,'immutable project'); END;
PRAGMA application_id=1346585857;
PRAGMA user_version=1;
