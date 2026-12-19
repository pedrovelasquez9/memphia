-- El CHECK de 0.2 solo admite 'constraint'. El valor por defecto conserva ese tipo.
DROP TRIGGER lock_revision;
ALTER TABLE knowledge_revision DROP COLUMN kind;
ALTER TABLE knowledge_revision ADD COLUMN kind TEXT NOT NULL DEFAULT 'constraint'
 CHECK(kind IN ('constraint','procedure'));
CREATE TRIGGER lock_revision BEFORE UPDATE OF knowledge_id,revision,base,kind,force,body,justification,origin,author ON knowledge_revision
BEGIN SELECT RAISE(ABORT,'immutable revision'); END;

-- Conservar los ámbitos anteriores y ampliar el conjunto de tipos admitidos.
DROP TRIGGER activate;
CREATE TABLE binding_v3(
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 scope TEXT NOT NULL CHECK(scope IN ('project','dir','file','command')),
 path TEXT NOT NULL CHECK((scope='project')=(path='')),
 PRIMARY KEY(knowledge_id,revision,scope,path),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision ON DELETE CASCADE
);
INSERT INTO binding_v3 SELECT * FROM revision_binding;
DROP TABLE revision_binding;
ALTER TABLE binding_v3 RENAME TO revision_binding;
CREATE TRIGGER activate BEFORE UPDATE OF state ON knowledge_revision
WHEN NEW.state='active' AND NOT EXISTS(
 SELECT 1 FROM approval JOIN revision_binding USING(knowledge_id,revision)
 WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approval and binding required'); END;
CREATE TRIGGER lock_binding BEFORE INSERT ON revision_binding WHEN EXISTS(
 SELECT 1 FROM approval WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approved revision'); END;
CREATE TRIGGER no_rebind BEFORE UPDATE ON revision_binding BEGIN SELECT RAISE(ABORT,'immutable binding'); END;
CREATE TRIGGER no_unbind BEFORE DELETE ON revision_binding
WHEN EXISTS(SELECT 1 FROM knowledge WHERE id=OLD.knowledge_id)
BEGIN SELECT RAISE(ABORT,'immutable binding'); END;

CREATE TABLE evidence_fragment(
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 path TEXT NOT NULL CHECK(length(path)>0),
 literal TEXT NOT NULL CHECK(length(literal) BETWEEN 1 AND 400),
 PRIMARY KEY(knowledge_id,revision,path,literal),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision ON DELETE CASCADE
);
CREATE TRIGGER lock_fragment BEFORE INSERT ON evidence_fragment WHEN EXISTS(
 SELECT 1 FROM approval WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'approved revision'); END;
CREATE TRIGGER no_edit_fragment BEFORE UPDATE ON evidence_fragment
BEGIN SELECT RAISE(ABORT,'immutable evidence'); END;
CREATE TRIGGER no_remove_fragment BEFORE DELETE ON evidence_fragment
WHEN EXISTS(SELECT 1 FROM knowledge WHERE id=OLD.knowledge_id)
BEGIN SELECT RAISE(ABORT,'immutable evidence'); END;
PRAGMA user_version=3;
