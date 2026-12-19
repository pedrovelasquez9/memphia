-- Dentro de BEGIN IMMEDIATE. Guardar también las propuestas de 0.1.
CREATE TEMP TABLE old_r AS SELECT * FROM knowledge_revision;
CREATE TEMP TABLE old_b AS SELECT * FROM revision_binding;
CREATE TEMP TABLE old_a AS SELECT * FROM approval;
DROP TABLE approval;
DROP TABLE revision_binding;
DROP TABLE knowledge_revision;

CREATE UNIQUE INDEX project_unit ON knowledge(project_id,id);
CREATE TABLE knowledge_revision(
 knowledge_id INTEGER NOT NULL REFERENCES knowledge ON DELETE CASCADE,
 revision INTEGER NOT NULL CHECK(revision>0),
 base INTEGER CHECK(base<revision),
 kind TEXT NOT NULL CHECK(kind='constraint'),
 force TEXT NOT NULL CHECK(force IN ('must','should')),
 body TEXT NOT NULL CHECK(length(body) BETWEEN 1 AND 400),
 justification TEXT,
 origin TEXT NOT NULL DEFAULT 'cli',
 state TEXT NOT NULL DEFAULT 'proposal' CHECK(state IN ('proposal','active','rejected','superseded')),
 author TEXT NOT NULL DEFAULT 'local',
 PRIMARY KEY(knowledge_id,revision),
 FOREIGN KEY(knowledge_id,base) REFERENCES knowledge_revision
);
CREATE UNIQUE INDEX one_active ON knowledge_revision(knowledge_id) WHERE state='active';
CREATE TABLE revision_binding(
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 scope TEXT NOT NULL CHECK(scope IN ('project','dir','file')),
 path TEXT NOT NULL CHECK((scope='project')=(path='')),
 PRIMARY KEY(knowledge_id,revision,scope,path),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision ON DELETE CASCADE
);
CREATE TABLE approval(
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 actor TEXT NOT NULL, approved_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
 PRIMARY KEY(knowledge_id,revision),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision ON DELETE CASCADE
);
INSERT INTO knowledge_revision SELECT r.*, 'desconocido (0.1)' FROM old_r r;
INSERT INTO revision_binding SELECT * FROM old_b;
INSERT INTO approval SELECT * FROM old_a;
DROP TABLE old_a;
DROP TABLE old_b;
DROP TABLE old_r;

CREATE TABLE evidence(
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 declaration TEXT NOT NULL CHECK(length(declaration) BETWEEN 1 AND 400),
 PRIMARY KEY(knowledge_id,revision),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision ON DELETE CASCADE
);
CREATE TABLE relation(
 project_id INTEGER NOT NULL,
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 kind TEXT NOT NULL CHECK(kind IN ('conflicts_with','supersedes')),
 target INTEGER NOT NULL CHECK(target!=knowledge_id), target_revision INTEGER NOT NULL,
 PRIMARY KEY(knowledge_id,revision,target),
 FOREIGN KEY(project_id,knowledge_id) REFERENCES knowledge(project_id,id),
 FOREIGN KEY(project_id,target) REFERENCES knowledge(project_id,id),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision ON DELETE CASCADE,
 FOREIGN KEY(target,target_revision) REFERENCES knowledge_revision ON DELETE CASCADE
);
CREATE INDEX incoming ON relation(target,target_revision);
-- Solo el contrato mínimo de integridad. Las consultas no emiten entregas.
CREATE TABLE delivery(
 id INTEGER PRIMARY KEY, knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 FOREIGN KEY(knowledge_id,revision) REFERENCES approval ON DELETE CASCADE
);

CREATE TRIGGER propose BEFORE INSERT ON knowledge_revision WHEN NEW.state!='proposal'
BEGIN SELECT RAISE(ABORT,'proposal required'); END;
CREATE TRIGGER lifecycle BEFORE UPDATE OF state ON knowledge_revision
WHEN NOT ((OLD.state='proposal' AND NEW.state IN ('active','rejected','superseded'))
 OR (OLD.state='active' AND NEW.state='superseded'))
BEGIN SELECT RAISE(ABORT,'invalid transition'); END;
CREATE TRIGGER activate BEFORE UPDATE OF state ON knowledge_revision
WHEN NEW.state='active' AND NOT EXISTS(
 SELECT 1 FROM approval JOIN revision_binding USING(knowledge_id,revision)
 WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approval and binding required'); END;
CREATE TRIGGER lock_revision BEFORE UPDATE OF knowledge_id,revision,base,kind,force,body,justification,origin,author ON knowledge_revision
BEGIN SELECT RAISE(ABORT,'immutable revision'); END;
CREATE TRIGGER lock_binding BEFORE INSERT ON revision_binding WHEN EXISTS(
 SELECT 1 FROM approval WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approved revision'); END;
CREATE TRIGGER lock_evidence BEFORE INSERT ON evidence WHEN EXISTS(
 SELECT 1 FROM approval WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approved revision'); END;
CREATE TRIGGER lock_relation BEFORE INSERT ON relation WHEN EXISTS(
 SELECT 1 FROM approval WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approved revision'); END;
CREATE TRIGGER no_rebind BEFORE UPDATE ON revision_binding BEGIN SELECT RAISE(ABORT,'immutable binding'); END;
CREATE TRIGGER no_reapprove BEFORE UPDATE ON approval BEGIN SELECT RAISE(ABORT,'immutable approval'); END;
CREATE TRIGGER no_edit_evidence BEFORE UPDATE ON evidence BEGIN SELECT RAISE(ABORT,'immutable evidence'); END;
CREATE TRIGGER no_edit_relation BEFORE UPDATE ON relation BEGIN SELECT RAISE(ABORT,'immutable relation'); END;
-- El borrado en cascada se permite solo al retirar la unidad completa.
CREATE TRIGGER no_revision_delete BEFORE DELETE ON knowledge_revision
WHEN EXISTS(SELECT 1 FROM knowledge WHERE id=OLD.knowledge_id)
BEGIN SELECT RAISE(ABORT,'immutable revision'); END;
CREATE TRIGGER no_unbind BEFORE DELETE ON revision_binding
WHEN EXISTS(SELECT 1 FROM knowledge WHERE id=OLD.knowledge_id)
BEGIN SELECT RAISE(ABORT,'immutable binding'); END;
CREATE TRIGGER no_unapprove BEFORE DELETE ON approval
WHEN EXISTS(SELECT 1 FROM knowledge WHERE id=OLD.knowledge_id)
BEGIN SELECT RAISE(ABORT,'immutable approval'); END;
CREATE TRIGGER no_remove_evidence BEFORE DELETE ON evidence
WHEN EXISTS(SELECT 1 FROM knowledge WHERE id=OLD.knowledge_id)
BEGIN SELECT RAISE(ABORT,'immutable evidence'); END;
CREATE TRIGGER no_remove_relation BEFORE DELETE ON relation
WHEN (SELECT count(*) FROM knowledge WHERE id IN (OLD.knowledge_id,OLD.target))=2
BEGIN SELECT RAISE(ABORT,'immutable relation'); END;
PRAGMA user_version=2;
