-- La revisión conserva autor, origen, texto y justificación. Sus bindings fijan
-- el alcance. Una activación sella todo el conjunto y permite referenciarlo.
-- El origen antiguo era texto libre. Ni siquiera una propuesta que se llamara
-- "direct" puede entrar por la vía reservada a instrucciones nuevas.
ALTER TABLE knowledge_revision ADD COLUMN direct_capture INTEGER NOT NULL DEFAULT 0
 CHECK(direct_capture IN (0,1));
CREATE TRIGGER lock_capture BEFORE UPDATE OF direct_capture ON knowledge_revision
BEGIN SELECT RAISE(ABORT,'immutable capture route'); END;
CREATE TABLE activation(
 knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 cause TEXT NOT NULL CHECK(cause IN ('manual','direct')),
 activated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
 policy_version INTEGER NOT NULL CHECK(policy_version>0),
 client TEXT, turn_ref TEXT, intent TEXT, modality TEXT,
 PRIMARY KEY(knowledge_id,revision),
 FOREIGN KEY(knowledge_id,revision) REFERENCES knowledge_revision ON DELETE CASCADE,
 CHECK(CASE cause WHEN 'manual' THEN
   client IS NULL AND turn_ref IS NULL AND intent IS NULL AND modality IS NULL
 ELSE
   client IS NOT NULL AND length(client) BETWEEN 1 AND 64
   AND client NOT GLOB '*[^a-zA-Z0-9._-]*'
   AND turn_ref IS NOT NULL AND length(turn_ref) BETWEEN 1 AND 160
   AND turn_ref NOT GLOB '*[^a-zA-Z0-9._:-]*'
   AND intent IS NOT NULL AND intent IN ('rule','decision','pattern')
   AND modality IS NOT NULL AND modality IN ('require','forbid','prefer')
 END)
) STRICT;

-- Solo hay constancia de la política anterior a la migración. No inferir
-- un turno ni un cliente de los datos de autor de una aprobación.
INSERT INTO activation(knowledge_id,revision,cause,activated_at,policy_version)
 SELECT knowledge_id,revision,'manual',approved_at,2 FROM approval;

CREATE TRIGGER manual_activation AFTER INSERT ON approval
BEGIN
 INSERT INTO activation(knowledge_id,revision,cause,activated_at,policy_version)
 VALUES(NEW.knowledge_id,NEW.revision,'manual',NEW.approved_at,2);
END;
CREATE TRIGGER require_support BEFORE INSERT ON activation
WHEN NOT EXISTS(
 SELECT 1 FROM knowledge_revision r
 WHERE r.knowledge_id=NEW.knowledge_id AND r.revision=NEW.revision AND r.state='proposal'
 AND ((NEW.cause='manual' AND r.direct_capture=0 AND EXISTS(
   SELECT 1 FROM approval a WHERE a.knowledge_id=r.knowledge_id AND a.revision=r.revision
     AND a.approved_at=NEW.activated_at))
 OR (NEW.cause='direct' AND r.direct_capture=1 AND r.origin='direct' AND r.force=CASE NEW.modality
     WHEN 'prefer' THEN 'should' ELSE 'must' END
   AND (SELECT count(*) FROM revision_binding b
        WHERE b.knowledge_id=r.knowledge_id AND b.revision=r.revision)=1)))
BEGIN SELECT RAISE(ABORT,'missing activation support'); END;
CREATE TRIGGER immutable_activation BEFORE UPDATE ON activation
BEGIN SELECT RAISE(ABORT,'immutable activation'); END;
CREATE TRIGGER keep_activation BEFORE DELETE ON activation
WHEN EXISTS(SELECT 1 FROM knowledge WHERE id=OLD.knowledge_id)
BEGIN SELECT RAISE(ABORT,'immutable activation'); END;

DROP TRIGGER activate;
CREATE TRIGGER activate BEFORE UPDATE OF state ON knowledge_revision
WHEN NEW.state='active' AND NOT EXISTS(
 SELECT 1 FROM activation JOIN revision_binding USING(knowledge_id,revision)
 WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'activation and binding required'); END;
DROP TRIGGER lock_binding;
DROP TRIGGER lock_evidence;
DROP TRIGGER lock_fragment;
DROP TRIGGER lock_relation;
CREATE TRIGGER lock_binding BEFORE INSERT ON revision_binding WHEN EXISTS(
 SELECT 1 FROM activation WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'sealed revision'); END;
CREATE TRIGGER lock_evidence BEFORE INSERT ON evidence WHEN EXISTS(
 SELECT 1 FROM activation WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'sealed revision'); END;
CREATE TRIGGER lock_fragment BEFORE INSERT ON evidence_fragment WHEN EXISTS(
 SELECT 1 FROM activation WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'sealed revision'); END;
CREATE TRIGGER lock_relation BEFORE INSERT ON relation WHEN EXISTS(
 SELECT 1 FROM activation WHERE knowledge_id=NEW.knowledge_id AND revision=NEW.revision)
BEGIN SELECT RAISE(ABORT,'sealed revision'); END;

-- Reconstruir también hook_last para que ON DELETE SET NULL no borre las
-- referencias a entregas anteriores al cambiar la clave externa de delivery.
CREATE TABLE delivery_v9(
 id INTEGER PRIMARY KEY, knowledge_id INTEGER NOT NULL, revision INTEGER NOT NULL,
 event_id INTEGER REFERENCES hook_event ON DELETE CASCADE, validity TEXT,
 FOREIGN KEY(knowledge_id,revision) REFERENCES activation ON DELETE CASCADE
);
INSERT INTO delivery_v9 SELECT id,knowledge_id,revision,event_id,validity FROM delivery;
CREATE TABLE last_v9(
 epoch INTEGER NOT NULL REFERENCES hook_epoch ON DELETE CASCADE,
 agent TEXT NOT NULL, unit INTEGER NOT NULL,
 delivery_id INTEGER REFERENCES delivery_v9 ON DELETE SET NULL,
 PRIMARY KEY(epoch,agent,unit)
);
INSERT INTO last_v9 SELECT epoch,agent,unit,delivery_id FROM hook_last;
DROP TABLE hook_last;
DROP TABLE delivery;
ALTER TABLE delivery_v9 RENAME TO delivery;
ALTER TABLE last_v9 RENAME TO hook_last;
CREATE INDEX delivered_event ON delivery(event_id);
CREATE INDEX delivered_revision ON delivery(knowledge_id,revision);
CREATE INDEX latest_delivery ON hook_last(delivery_id);
CREATE TRIGGER deliver_active BEFORE INSERT ON delivery WHEN NOT EXISTS(
 SELECT 1 FROM knowledge_revision WHERE knowledge_id=NEW.knowledge_id
 AND revision=NEW.revision AND state='active')
BEGIN SELECT RAISE(ABORT,'active revision required'); END;
PRAGMA user_version=9;
