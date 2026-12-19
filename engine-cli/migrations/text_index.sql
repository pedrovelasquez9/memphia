-- Derived data. Running this file again rebuilds the index from the approved rules and the memories.
DROP TRIGGER IF EXISTS index_rule;
DROP TRIGGER IF EXISTS unindex_rule;
DROP TRIGGER IF EXISTS unindex_deleted_rule;
DROP TRIGGER IF EXISTS index_memory;
DROP TRIGGER IF EXISTS unindex_memory;
DROP TABLE IF EXISTS rule_text;
DROP TABLE IF EXISTS memory_text;
CREATE VIRTUAL TABLE rule_text USING fts5(body, tokenize='unicode61 remove_diacritics 2');
CREATE VIRTUAL TABLE memory_text USING fts5(body, tokenize='unicode61 remove_diacritics 2');
-- Deleted text must not survive inside the index.
INSERT INTO rule_text(rule_text,rank) VALUES('secure-delete',1);
INSERT INTO memory_text(memory_text,rank) VALUES('secure-delete',1);
INSERT INTO rule_text(rowid,body) SELECT knowledge_id,body FROM knowledge_revision WHERE state='active';
INSERT INTO memory_text(rowid,body) SELECT id,body FROM memory;
CREATE TRIGGER index_rule AFTER UPDATE OF state ON knowledge_revision WHEN NEW.state='active'
BEGIN INSERT INTO rule_text(rowid,body) VALUES(NEW.knowledge_id,NEW.body); END;
CREATE TRIGGER unindex_rule AFTER UPDATE OF state ON knowledge_revision WHEN OLD.state='active'
BEGIN DELETE FROM rule_text WHERE rowid=OLD.knowledge_id; END;
CREATE TRIGGER unindex_deleted_rule AFTER DELETE ON knowledge_revision WHEN OLD.state='active'
BEGIN DELETE FROM rule_text WHERE rowid=OLD.knowledge_id; END;
CREATE TRIGGER index_memory AFTER INSERT ON memory
BEGIN INSERT INTO memory_text(rowid,body) VALUES(NEW.id,NEW.body); END;
CREATE TRIGGER unindex_memory AFTER DELETE ON memory
BEGIN DELETE FROM memory_text WHERE rowid=OLD.id; END;
