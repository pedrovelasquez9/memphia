-- El primer init explícito vincula los proyectos anteriores. Reutilizar la ruta
-- no sustituye la asociación previa si más tarde se restaura el Git original.
ALTER TABLE project_location RENAME TO old_location;
CREATE TABLE project_location(
 common_dir TEXT NOT NULL,
 token TEXT NOT NULL CHECK(length(token) IN (0,32)),
 project_id INTEGER NOT NULL REFERENCES project,
 PRIMARY KEY(common_dir,token)
);
INSERT INTO project_location SELECT common_dir,'',project_id FROM old_location;
DROP TABLE old_location;
PRAGMA user_version=8;
