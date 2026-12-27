use crate::{
    Result,
    repo::{Repo, database, identity},
};
use memphia_core::{Force, Rule, Scope};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub const TEXT_INDEX: &str = include_str!("../migrations/text_index.sql");

#[test]
fn sqlite_includes_the_wal_page_size_fix() {
    // RUSTSEC-2026-0459: check the linked engine, including on packaging runners.
    assert!(
        rusqlite::version_number() >= 3_054_000,
        "SQLite {}",
        rusqlite::version()
    );
}

#[cfg(test)]
mod activation_tests;

/// Reading never creates anything. Saving creates the project. Only `Init` migrates old data.
#[derive(Clone, Copy, PartialEq)]
pub enum Access {
    Read,
    Save,
    Init(Choice),
}
/// Answer of the person when a moved repository cannot be recognized without doubt.
#[derive(Clone, Copy, PartialEq)]
pub enum Choice {
    Unset,
    Existing(i64),
    New,
}

/// The repository may belong to several saved projects and only the person knows which.
#[derive(Debug)]
pub struct Undecided(String);
impl std::fmt::Display for Undecided {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}
impl std::error::Error for Undecided {}

pub struct Store {
    pub(crate) db: Connection,
    /// 0 while the repository has nothing saved. No row uses it, so every query comes back empty.
    pub project: i64,
    pub notice: Option<&'static str>,
}

fn moved() -> &'static str {
    say!(
        "Memphia · This repository moved to another folder. Its memory was recovered.",
        "Memphia · Este repositorio ha cambiado de carpeta. Se ha recuperado su memoria."
    )
}
fn unlinked() -> &'static str {
    say!(
        "Run memphia init in this project to link its earlier data",
        "Ejecuta memphia init en este proyecto para vincular sus datos anteriores"
    )
}
const APPLICATION: i64 = 1346585857;
pub const SCHEMA: i64 = 13;
const WAIT: Duration = Duration::from_secs(5);

enum Location {
    Known(i64),
    Moved {
        project: i64,
        from: String,
    },
    /// The person said that the repository cloned again in this folder is this project.
    Replaced(i64),
    Unlinked(i64),
    New,
}

fn apply_schema(db: &Connection, version: i64) -> Result<()> {
    for (target, step) in [
        (1, include_str!("../migrations/0001.sql")),
        (2, include_str!("../migrations/0002.sql")),
        (3, include_str!("../migrations/0003.sql")),
        (4, include_str!("../migrations/0004.sql")),
        (5, include_str!("../migrations/0005.sql")),
        (6, include_str!("../migrations/0006.sql")),
        (7, TEXT_INDEX),
        (7, include_str!("../migrations/0007.sql")),
        (8, include_str!("../migrations/0008.sql")),
        (9, include_str!("../migrations/0009.sql")),
        (10, include_str!("../migrations/0010.sql")),
        (11, include_str!("../migrations/0011.sql")),
        (12, include_str!("../migrations/0012.sql")),
        (13, include_str!("../migrations/0013.sql")),
    ] {
        if version < target {
            db.execute_batch(step)?;
        }
    }
    Ok(())
}

/// Create a private, independently verified SQLite snapshot. Publish atomically
/// only after the copy is complete. A restore always needs an empty destination.
pub fn snapshot(repo: &Repo, file: &Path, restore: bool, json_mode: bool) -> Result<String> {
    let primary = database(Some(repo), restore)?;
    let other = std::path::absolute(file)?;
    let (source, target) = if restore {
        (other, primary)
    } else {
        (primary, other)
    };
    let parent = target
        .parent()
        .ok_or("invalid_destination")?
        .canonicalize()?;
    if repo.contains(&parent) || target.try_exists()? {
        return Err("unsafe_or_existing_destination".into());
    }
    {
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut path = target.as_os_str().to_owned();
            path.push(suffix);
            if Path::new(&path).try_exists()? {
                return Err("existing_database_files".into());
            }
        }
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let db = Connection::open_with_flags(&source, flags)?;
    db.execute_batch("PRAGMA trusted_schema=OFF;")?;
    if version(&db)? != (APPLICATION, SCHEMA) {
        return Err("incompatible_snapshot".into());
    }
    verify(&db)?;
    let temp = tempfile::NamedTempFile::new_in(&parent)?;
    db.execute("VACUUM INTO ?", [temp.path().to_str().ok_or("path")?])?;
    {
        let copy = Connection::open_with_flags(
            temp.path(),
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        copy.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")?;
        if version(&copy)? != (APPLICATION, SCHEMA) {
            return Err("incompatible_snapshot".into());
        }
        if restore {
            let reference = Connection::open_in_memory()?;
            apply_schema(&reference, 0)?;
            fn schema(db: &Connection) -> rusqlite::Result<Vec<String>> {
                db.prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY name,type")?
               .query_map([],|r|r.get(0))?.collect()
            }
            if schema(&reference)? != schema(&copy)? {
                return Err("unexpected_schema".into());
            }
            // An old prompt must never authorize a new write.
            copy.execute_batch("DELETE FROM capture_turn;")?;
        }
        verify(&copy)?;
    }
    temp.as_file().sync_all()?;
    temp.persist_noclobber(&target)?;
    Ok(crate::display(
        json_mode,
        serde_json::json!({"file":target,"schema":SCHEMA,"verified":true}),
        format!("{} · SQLite {SCHEMA}", target.display()),
    ))
}

fn connect(path: &Path, access: Access, wait: Duration) -> Result<Connection> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    if access != Access::Read {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let db = Connection::open_with_flags(path, flags)?;
    db.busy_timeout(wait)?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA recursive_triggers=ON;",
    )?;
    Ok(db)
}

fn version(db: &Connection) -> Result<(i64, i64)> {
    Ok((
        db.query_row("PRAGMA application_id", [], |row| row.get(0))?,
        db.query_row("PRAGMA user_version", [], |row| row.get(0))?,
    ))
}

/// Returns whether it created the schema.
fn prepare(db: &Connection, path: &Path, access: Access) -> Result<bool> {
    match version(db)? {
        (APPLICATION, SCHEMA) => Ok(false),
        (APPLICATION, version @ 1..SCHEMA) if matches!(access, Access::Init(_)) => {
            backup(path, version)?;
            apply_schema(db, version)?;
            verify(db)?;
            Ok(false)
        }
        (APPLICATION, 1..SCHEMA) => Err(say!(
            "Run memphia setup to update the data",
            "Ejecuta memphia setup para actualizar el esquema de datos"
        )
        .into()),
        (0, 0)
            if access != Access::Read
                && !db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |row| {
                    row.get::<_, bool>(0)
                })? =>
        {
            apply_schema(db, 0)?;
            Ok(true)
        }
        (APPLICATION, version) if version > SCHEMA => Err(say!(
            "The data is from a newer version of Memphia. Restart this agent session, or install that version here",
            "Los datos son de una versión más reciente de Memphia. Reinicia esta sesión del agente o instala aquí esa versión"
        )
        .into()),
        _ => Err(say!(
            "Unknown database or schema version",
            "Base o versión de esquema desconocida"
        )
        .into()),
    }
}

/// Creates or migrates the database without needing a repository.
pub fn initialize() -> Result<PathBuf> {
    let path = database(None, true)?;
    let access = Access::Init(Choice::Unset);
    let mut db = connect(&path, access, WAIT)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    prepare(&tx, &path, access)?;
    tx.commit()?;
    let _: String = db.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
    Ok(path)
}

/// Version of the existing database, without creating or changing it.
pub fn inspect() -> Result<Option<(PathBuf, i64)>> {
    let Some(path) = existing(None)? else {
        return Ok(None);
    };
    match version(&connect(&path, Access::Read, WAIT)?)? {
        (APPLICATION, version) => Ok(Some((path, version))),
        _ => Err(say!(
            "Unknown database or schema version",
            "Base o versión de esquema desconocida"
        )
        .into()),
    }
}

/// Whether a newer Memphia has already updated the data, so this one cannot use it.
pub fn outdated() -> bool {
    matches!(inspect(), Ok(Some((_, version))) if version > SCHEMA)
}

/// The database for questions about every project, or nothing before the first use.
pub fn shared(wait: Duration) -> Result<Option<Connection>> {
    let Some(path) = existing(None)? else {
        return Ok(None);
    };
    let db = connect(&path, Access::Read, wait)?;
    prepare(&db, &path, Access::Read)?;
    Ok(Some(db))
}

/// Rules and memories of a repository and whether its folder has moved, without changing anything.
pub fn look(repo: &Repo) -> Result<(i64, i64, bool)> {
    let Some(path) = existing(Some(repo))? else {
        return Ok((0, 0, false));
    };
    let db = connect(&path, Access::Read, WAIT)?;
    prepare(&db, &path, Access::Read)?;
    let dir = repo
        .common
        .to_str()
        .ok_or(say!("The Git path is not UTF-8", "Ruta Git no UTF-8"))?;
    let token = identity(&repo.common)?;
    let (project, moved) = match locate(&db, dir, token.as_deref(), Choice::Unset)? {
        Location::Known(project) => (project, false),
        Location::Moved { project, .. } => (project, true),
        Location::Replaced(project) => (project, false),
        Location::New => return Ok((0, 0, false)),
        Location::Unlinked(_) => return Err(unlinked().into()),
    };
    let (rules, memories) = db.query_row(
        "SELECT (SELECT count(*) FROM knowledge JOIN knowledge_revision ON knowledge.id=knowledge_id
            WHERE state='active' AND project_id=?1),(SELECT count(*) FROM memory WHERE project_id=?1)",
        [project],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok((rules, memories, moved))
}

fn existing(repo: Option<&Repo>) -> Result<Option<PathBuf>> {
    match database(repo, false) {
        Ok(path) => Ok(path.try_exists()?.then_some(path)),
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Finds the project of a repository by its path and its identifier. An unknown path with a
/// known identifier is a moved folder or a copy, and only the simple cases are decided here.
fn locate(db: &Connection, dir: &str, token: Option<&str>, choice: Choice) -> Result<Location> {
    let found: Option<(i64, String)> = db
        .query_row(
            "SELECT project_id,token FROM project_location WHERE common_dir=?1 AND token IN (?2,'')
 ORDER BY token DESC LIMIT 1",
            params![dir, token.unwrap_or_default()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((project, saved)) = found {
        if choice == Choice::New || matches!(choice, Choice::Existing(id) if id != project) {
            return Err(text!(
                "This repository already uses project {project}",
                "Este repositorio ya usa el proyecto {project}"
            )
            .into());
        }
        return Ok(if saved.is_empty() {
            Location::Unlinked(project)
        } else {
            Location::Known(project)
        });
    }
    let places = db
        .prepare(
            "SELECT project_id,common_dir FROM project_location WHERE token=? ORDER BY project_id",
        )?
        .query_map([token], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(i64, String)>>>()?;
    // Projects that lived in this folder and kept something. The folder may have been cloned
    // again, or reused for another repository, so the person decides.
    let replaced = db
        .prepare(
            "SELECT project_id FROM project_location l WHERE common_dir=?1 AND token NOT IN (?2,'')
 AND (EXISTS(SELECT 1 FROM memory WHERE project_id=l.project_id)
 OR EXISTS(SELECT 1 FROM knowledge WHERE project_id=l.project_id)
 OR EXISTS(SELECT 1 FROM work_state WHERE project_id=l.project_id AND progress IS NOT NULL))
 ORDER BY project_id",
        )?
        .query_map(params![dir, token.unwrap_or_default()], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    let mut gone: Vec<_> = places
        .iter()
        .filter(|(_, from)| !identity(Path::new(from)).is_ok_and(|found| found.as_deref() == token))
        .cloned()
        .collect();
    match choice {
        Choice::New => return Ok(Location::New),
        Choice::Existing(id) if replaced.contains(&id) => return Ok(Location::Replaced(id)),
        Choice::Existing(id) => {
            return gone
                .into_iter()
                .find(|(project, _)| *project == id)
                .map(|(project, from)| Location::Moved { project, from })
                .ok_or_else(|| {
                    say!(
                        "That project is not an option for this repository",
                        "Ese proyecto no es una opción para este repositorio"
                    )
                    .into()
                });
        }
        Choice::Unset if gone.is_empty() && replaced.is_empty() => return Ok(Location::New),
        Choice::Unset if places.len() == 1 && replaced.is_empty() => {
            let (project, from) = gone.remove(0);
            return Ok(Location::Moved { project, from });
        }
        Choice::Unset => (),
    }
    let mut message = String::from(say!(
        "Memphia · It is not clear which project this folder belongs to. The person must choose in the terminal:",
        "Memphia · No está claro a qué proyecto pertenece esta carpeta. La persona debe elegir en la terminal:"
    ));
    gone.extend(
        replaced
            .into_iter()
            .map(|project| (project, dir.to_owned())),
    );
    for (project, from) in gone {
        let memories: i64 = db.query_row(
            "SELECT count(*) FROM memory WHERE project_id=?",
            [project],
            |row| row.get(0),
        )?;
        message.push_str(&text!(
            "\n  memphia init --project {project} · was in {} · memories: {memories}",
            "\n  memphia init --project {project} · estaba en {} · recuerdos: {memories}",
            from.trim_start_matches(r"\\?\")
        ));
    }
    message.push_str(say!(
        "\n  memphia init --new · start without memory",
        "\n  memphia init --new · empezar sin memoria"
    ));
    Err(Box::new(Undecided(message)))
}

/// Tasks and hook sessions are stored by the path of their worktree, inside the Git folder.
fn relocate(db: &Connection, project: i64, token: &str, from: &str, to: &str) -> Result<()> {
    db.execute(
        "UPDATE project_location SET common_dir=? WHERE common_dir=? AND token=?",
        params![to, from, token],
    )?;
    for table in ["work_state", "hook_epoch"] {
        db.execute(
            &format!(
                "UPDATE {table} SET tree=?1||substr(tree,length(?2)+1) WHERE project_id=?3
 AND (tree=?2 OR substr(tree,1,length(?2)+1)=?2||?4)"
            ),
            params![to, from, project, std::path::MAIN_SEPARATOR_STR],
        )?;
    }
    Ok(())
}

impl Store {
    pub fn open(repo: &Repo, access: Access) -> Result<Self> {
        Self::open_bounded(repo, access, WAIT)
    }
    pub fn open_bounded(repo: &Repo, access: Access, wait: Duration) -> Result<Self> {
        let ready = |db, project| Self {
            db,
            project,
            notice: None,
        };
        let path = if access != Access::Read {
            database(Some(repo), true)?
        } else if let Some(path) = existing(Some(repo))? {
            path
        } else {
            let db = Connection::open_in_memory()?;
            apply_schema(&db, 0)?;
            return Ok(ready(db, 0));
        };
        let mut db = connect(&path, access, wait)?;
        let dir = repo
            .common
            .to_str()
            .ok_or(say!("The Git path is not UTF-8", "Ruta Git no UTF-8"))?;
        if access == Access::Read {
            prepare(&db, &path, access)?;
            let token = identity(&repo.common)?;
            match locate(&db, dir, token.as_deref(), Choice::Unset)? {
                Location::Known(project) => return Ok(ready(db, project)),
                Location::New => return Ok(ready(db, 0)),
                Location::Unlinked(_) => return Err(unlinked().into()),
                Location::Moved { .. } | Location::Replaced(_) => (),
            }
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let created = prepare(&tx, &path, access)?;
        let choice = match access {
            Access::Init(choice) => choice,
            _ => Choice::Unset,
        };
        let token = match identity(&repo.common)? {
            Some(token) => token,
            None => repo.create_identity(&tx)?,
        };
        let mut notice = None;
        let project = match locate(&tx, dir, Some(&token), choice)? {
            Location::Known(project) => project,
            Location::Moved { project, from } => {
                relocate(&tx, project, &token, &from, dir)?;
                notice = Some(moved());
                project
            }
            Location::Replaced(project) => {
                tx.execute(
                    "UPDATE project_location SET token=? WHERE common_dir=? AND project_id=?",
                    params![token, dir, project],
                )?;
                project
            }
            Location::Unlinked(project) if matches!(access, Access::Init(_)) => {
                tx.execute(
                    "UPDATE project_location SET token=? WHERE common_dir=? AND token=''",
                    params![token, dir],
                )?;
                project
            }
            Location::Unlinked(_) => return Err(unlinked().into()),
            Location::New => {
                tx.execute("INSERT INTO project DEFAULT VALUES", [])?;
                let project = tx.last_insert_rowid();
                tx.execute(
                    "INSERT INTO project_location VALUES(?,?,?)",
                    params![dir, token, project],
                )?;
                project
            }
        };
        tx.commit()?;
        if created || matches!(access, Access::Init(_)) {
            let _: String = db.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        }
        Ok(Self {
            db,
            project,
            notice,
        })
    }

    pub fn rules(&self, explain: Option<i64>) -> Result<Vec<Rule>> {
        let mut stmt = self.db.prepare(
            "SELECT k.id,r.revision,r.force,r.body,b.scope,b.path,r.kind,activation.client
 FROM knowledge k JOIN knowledge_revision r ON k.id=r.knowledge_id
 JOIN activation USING(knowledge_id,revision)
 JOIN revision_binding b USING(knowledge_id,revision)
 WHERE k.project_id=? AND r.state='active' ORDER BY k.id",
        )?;
        let mut rows = stmt.query([self.project])?;
        let mut rules: Vec<Rule> = Vec::new();
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            let path = row.get(5)?;
            let scope = match row.get::<_, String>(4)?.as_str() {
                "project" => Scope::Project,
                "dir" => Scope::Dir(path),
                "file" => Scope::File(path),
                "command" => Scope::Command(path),
                _ => return Err(say!("Invalid scope", "Ámbito inválido").into()),
            };
            if let Some(last) = rules.last_mut()
                && last.id == id
            {
                last.scopes.push(scope);
                continue;
            }
            let force = match row.get::<_, String>(2)?.as_str() {
                "must" => Force::Must,
                "should" => Force::Should,
                _ => return Err(say!("Invalid priority", "Prioridad inválida").into()),
            };
            rules.push(Rule {
                direct_client: row.get(7)?,
                id,
                kind: row.get(6)?,
                revision: row.get(1)?,
                body: row.get(3)?,
                force,
                active: true,
                validity: Default::default(),
                scopes: vec![scope],
            });
        }
        if let Some(id) = explain
            && !rules.iter().any(|r| r.id == id)
            && let Some(revision) = self.db.query_row(
                "SELECT max(revision) FROM knowledge_revision JOIN knowledge ON knowledge_id=id
                 WHERE id=? AND project_id=?",
                params![id, self.project],
                |r| r.get::<_, Option<i64>>(0),
            )?
        {
            rules.push(Rule {
                direct_client: None,
                id,
                revision,
                kind: String::new(),
                body: String::new(),
                force: Force::Should,
                active: false,
                validity: Default::default(),
                scopes: vec![],
            });
        }
        Ok(rules)
    }
}
fn verify(db: &Connection) -> Result<()> {
    let integrity: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    // Both the source and its backup are verified before the first schema change.
    let support = if version(db)?.1 >= 9 {
        "activation"
    } else {
        "approval"
    };
    if integrity != "ok"
        || db.prepare("PRAGMA foreign_key_check")?.exists([])?
        || db
            .prepare(&format!(
                "SELECT 1 FROM knowledge_revision r WHERE state='active' AND NOT EXISTS
 (SELECT 1 FROM {support} JOIN revision_binding USING(knowledge_id,revision)
 WHERE knowledge_id=r.knowledge_id AND revision=r.revision)"
            ))?
            .exists([])?
    {
        return Err(say!(
            "The database is damaged. Update cancelled",
            "Base inconsistente. Migración cancelada"
        )
        .into());
    }
    Ok(())
}

// The write lock of the caller keeps the source of this second connection stable.
fn backup(path: &Path, version: i64) -> Result<()> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let source = Connection::open_with_flags(path, flags)?;
    verify(&source)?;
    let suffix: String = source.query_row("SELECT hex(randomblob(8))", [], |r| r.get(0))?;
    let copy = path.with_file_name(format!("memphia-v{version}-{suffix}.bak"));
    source.execute(
        "VACUUM INTO ?",
        [copy
            .to_str()
            .ok_or(say!("The path is not UTF-8", "Ruta no UTF-8"))?],
    )?;
    let saved = Connection::open_with_flags(copy, flags)?;
    verify(&saved)?;
    if saved.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? != version {
        return Err(say!("The copy could not be verified", "Copia no verificable").into());
    }
    Ok(())
}
