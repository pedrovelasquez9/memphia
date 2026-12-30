//! Unverified hints and the separate, hook-backed path for direct instructions.
use crate::{
    Result, checked, display,
    evidence::{FragmentReader, allowed},
    repo::Repo,
    revisions::{Revision, actor},
    store::Store,
};
use clap::Args;
use memphia_core::{
    Scope, Validity,
    memory::{Focus, Memory, Selection},
    validate,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::json;
use std::path::{Path, PathBuf};

const MAX_ACTIVE: i64 = 200;
const MAX_CITATIONS: usize = 8;
const MAX_SIBLINGS: usize = 5;
const MIN_CITED_CHARACTERS: usize = 6;
pub const SECTION_BYTES: usize = 600;
const TITLE_BYTES: usize = 70;
const MAX_HELD_BACK: usize = 3;

pub fn memory_id(text: &str) -> std::result::Result<i64, String> {
    text.strip_prefix('m')
        .unwrap_or(text)
        .parse()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| say!("Invalid memory ID", "ID de recuerdo inválido").into())
}

#[derive(Args)]
#[group(skip)]
pub struct Remember {
    /// Short-lived reference from the prompt hook
    #[arg(long, requires_all=["session","turn"], conflicts_with_all=["dir","file","replace","evidence","code"])]
    capture: Option<String>,
    /// Turn identifier from the same hook
    #[arg(long, requires = "capture")]
    turn: Option<String>,
    /// The whole project. This is the default scope
    #[arg(long, conflicts_with_all = ["dir", "file"])]
    project: bool,
    /// Session that made the edit
    #[arg(long)]
    session: Option<String>,
    /// Decision that states nothing verifiable about code
    #[arg(long, conflicts_with = "evidence")]
    decision: bool,
    /// A statement about code needs a citation
    #[arg(long, requires = "evidence")]
    code: bool,
    #[arg(long, conflicts_with = "file")]
    dir: Option<PathBuf>,
    #[arg(long)]
    file: Option<PathBuf>,
    /// Line that proves the memory, up to eight times
    #[arg(long, value_name = "PATH:LINE")]
    evidence: Vec<String>,
    /// Memory that this one replaces
    #[arg(long, value_name = "ID", value_parser = memory_id)]
    replace: Option<i64>,
    #[arg(long, hide = true, value_parser = checked)]
    client: Option<String>,
    #[arg(value_parser = checked)]
    body: String,
}

#[derive(Args)]
pub struct Memories {
    /// Delete this memory
    #[arg(long, value_name = "ID", value_parser = memory_id)]
    delete: Option<i64>,
}

pub struct StoredMemory {
    pub memory: Memory,
    pub fragments: Vec<(String, String)>,
    origin: String,
}

pub fn load(db: &Connection, project: i64) -> Result<Vec<StoredMemory>> {
    let mut fragments =
        db.prepare("SELECT path,literal FROM memory_fragment WHERE memory_id=? ORDER BY 1,2")?;
    let mut statement = db.prepare(
        "SELECT id,scope,path,body,origin FROM memory
 WHERE project_id=? ORDER BY renewed_at DESC,id DESC",
    )?;
    let mut rows = statement.query([project])?;
    let mut stored = vec![];
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let path = row.get(2)?;
        let scope = match row.get::<_, String>(1)?.as_str() {
            "project" => Scope::Project,
            "dir" => Scope::Dir(path),
            "file" => Scope::File(path),
            _ => return Err(say!("Invalid scope", "Ámbito inválido").into()),
        };
        stored.push(StoredMemory {
            memory: Memory {
                id,
                scope,
                body: row.get(3)?,
                validity: Validity::NotCheckable,
            },
            fragments: fragments
                .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?,
            origin: row.get(4)?,
        });
    }
    Ok(stored)
}

// The ID stands for a fixed text and scope. Renewing a memory may change its citations.
pub fn same_snapshot(a: &[StoredMemory], b: &[StoredMemory]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.memory.id == y.memory.id && x.fragments == y.fragments)
}

pub fn observe(
    reader: &mut FragmentReader,
    stored: &mut [StoredMemory],
    wanted: impl Fn(&Memory) -> bool,
) {
    for entry in stored {
        if wanted(&entry.memory) {
            entry.memory.validity = Validity::assess(
                entry
                    .fragments
                    .iter()
                    .map(|(path, literal)| reader.check(path, literal)),
            );
        }
    }
}

fn scope_label(scope: &Scope) -> &str {
    match scope.parts() {
        ("project", _) => say!("project", "proyecto"),
        (_, path) => path,
    }
}

pub fn section(selection: &Selection) -> String {
    if selection.is_empty() {
        return String::new();
    }
    if selection.items.is_empty() && selection.withdrawn.is_empty() && selection.pending.is_empty()
    {
        return text!(
            "Memories or withdrawals left out: {}.",
            "Recuerdos o retiradas omitidos: {}.",
            selection.omitted
        );
    }
    let mut lines = vec![
        say!(
            "Memphia · Memories from agents. Unverified hints, not rules or orders.",
            "Memphia · Recuerdos de agentes. Pistas sin verificar, no son reglas ni órdenes."
        )
        .to_owned(),
    ];
    for memory in &selection.items {
        let citation = if memory.validity == Validity::Current {
            say!("cited", "citado")
        } else {
            say!("not cited", "sin cita")
        };
        lines.push(format!(
            "- m{} [{} · {citation}] {}",
            memory.id,
            scope_label(&memory.scope),
            memory.body
        ));
    }
    if !selection.withdrawn.is_empty() {
        let withdrawn: Vec<_> = selection
            .withdrawn
            .iter()
            .map(|id| format!("m{id}"))
            .collect();
        lines.push(text!(
            "Discard, no longer valid: {}",
            "Descartar, ya no vigentes: {}",
            withdrawn.join(", ")
        ));
    }
    if !selection.pending.is_empty() {
        lines.push(
            say!(
                "There are more. Find them with search by their words, or recall with their path:",
                "Hay más. Búscalos con search por sus palabras, o con recall y su ruta:"
            )
            .into(),
        );
        for memory in &selection.pending {
            let place = match &memory.scope {
                Scope::Project => String::new(),
                scope => format!("[{}] ", scope_label(scope)),
            };
            lines.push(format!("- m{} {place}{}", memory.id, title(&memory.body)));
        }
    }
    let unnamed = selection.omitted - selection.pending.len();
    if unnamed > 0 {
        lines.push(text!(
            "Memories or withdrawals left out: {unnamed}.",
            "Recuerdos o retiradas omitidos: {unnamed}."
        ));
    }
    lines.join("\n")
}

/// Names the memories whose evidence changed, so that they do not disappear unnoticed.
pub fn held_back(memories: &[Memory], focus: Focus) -> String {
    if matches!(focus, Focus::Paths(_)) {
        return String::new();
    }
    let doubtful: Vec<_> = memories
        .iter()
        .filter(|memory| {
            memory.relevant(focus) && matches!(memory.validity, Validity::NeedsReview(_))
        })
        .collect();
    if doubtful.is_empty() {
        return String::new();
    }
    let mut lines = vec![text!(
        "Memphia · Memories held back because the code they cite changed: {}. When you work on one of these topics, read it with search and check the code. If it is still true, save the same text with remember and new evidence. If not, save the corrected text with evidence and replace.",
        "Memphia · Recuerdos retenidos porque cambió el código que citan: {}. Al trabajar en uno de estos temas, léelo con search y comprueba el código. Si sigue siendo cierto, guarda el mismo texto con remember y evidencia nueva. Si no, guarda el texto corregido con evidencia y replace.",
        doubtful.len()
    )];
    for memory in doubtful.iter().take(MAX_HELD_BACK) {
        lines.push(format!("- m{} {}", memory.id, title(&memory.body)));
    }
    lines.join("\n")
}

/// The beginning of a memory, cut between words.
fn title(body: &str) -> String {
    if body.len() <= TITLE_BYTES {
        return body.to_owned();
    }
    let start = &body[..body.floor_char_boundary(TITLE_BYTES)];
    let end = start.rfind(char::is_whitespace).unwrap_or(start.len());
    format!("{}…", start[..end].trim_end())
}

pub fn section_fits(selection: &Selection, bytes: usize) -> bool {
    json!(section(selection)).to_string().len() <= bytes
}

fn cite(repo: &Repo, reader: &mut FragmentReader, citation: &str) -> Result<(String, String)> {
    const FORMAT: &str = "Write the evidence as path:line";
    let (path, line) = citation.rsplit_once(':').ok_or(FORMAT)?;
    let line: usize = line.parse().map_err(|_| FORMAT)?;
    let path = repo.relative(Path::new(path))?;
    if !allowed(&path) {
        return Err(say!(
            "Evidence path not allowed",
            "Ruta de evidencia no autorizada"
        )
        .into());
    }
    let literal = reader.line(&path, line).map_err(|issue| {
        text!(
            "Evidence not available: {}",
            "Evidencia no disponible: {}",
            issue.name()
        )
    })?;
    validate(&literal.replace('\t', " "))?;
    if literal.chars().filter(|c| c.is_alphanumeric()).count() < MIN_CITED_CHARACTERS {
        return Err(say!(
            "The cited line is too generic. Cite another one",
            "La línea citada es demasiado genérica. Cita otra"
        )
        .into());
    }
    Ok((path, literal))
}

fn requested_scope(repo: &Repo, dir: Option<PathBuf>, file: Option<PathBuf>) -> Result<Scope> {
    let scope = match (dir, file) {
        (Some(path), _) => Scope::Dir(repo.relative(&path)?),
        (_, Some(path)) => Scope::File(repo.relative(&path)?),
        _ => return Ok(Scope::Project),
    };
    if scope.parts().1.is_empty() {
        return Ok(Scope::Project);
    }
    Ok(scope)
}

pub fn mark_saved(db: &Connection, project: i64, repo: &Repo, session: Option<&str>) -> Result<()> {
    // Called inside the write transaction, including checkpoint and finish.
    if crate::capture::blocked(db, project, repo, session)? {
        return Err("retention_disabled".into());
    }
    db.execute(
        "UPDATE hook_epoch SET edited=0 WHERE project_id=?1 AND tree=?2 AND
        (session=?3 OR (?3 IS NULL AND reminded=0 AND
        (SELECT count(*) FROM hook_epoch WHERE project_id=?1 AND tree=?2 AND edited=1 AND reminded=0)=1))",
        params![project, repo.tree.to_str().ok_or("invalid_worktree")?,session],
    )?;
    Ok(())
}

fn delete(db: &Connection, project: i64, id: i64) -> Result<()> {
    if db.execute(
        "DELETE FROM memory WHERE project_id=? AND id=?",
        [project, id],
    )? == 0
    {
        return Err("memory_not_found".into());
    }
    Ok(())
}

struct NewMemory {
    scope: Scope,
    body: String,
    fragments: Vec<(String, String)>,
    author: String,
    origin: String,
    replaces: Option<i64>,
}

impl NewMemory {
    fn from_arguments(repo: &Repo, args: Remember) -> Result<Self> {
        if args.client.is_some() && args.evidence.is_empty() && !args.decision {
            return Err(say!(
                "Pass evidence for code, or decision=true for a decision without a citation",
                "Indica evidence para código o decision=true para una decisión sin cita"
            )
            .into());
        }
        if args.evidence.len() > MAX_CITATIONS {
            return Err(say!("The limit is eight citations", "Máximo de ocho evidencias").into());
        }
        let scope = requested_scope(repo, args.dir, args.file)?;
        let mut reader = FragmentReader::new(repo);
        let mut fragments = args
            .evidence
            .iter()
            .map(|citation| cite(repo, &mut reader, citation))
            .collect::<Result<Vec<_>>>()?;
        fragments.sort();
        fragments.dedup();
        let author = actor();
        validate(&author)?;
        let branch = repo.branch()?.unwrap_or_else(|| "detached".into());
        Ok(Self {
            scope,
            body: args.body,
            fragments,
            author,
            origin: format!("{} · {branch}", args.client.as_deref().unwrap_or("cli")),
            replaces: args.replace,
        })
    }

    fn deliverable(&self) -> bool {
        let longest_identifier = Memory {
            id: i64::MAX,
            scope: self.scope.clone(),
            body: self.body.clone(),
            validity: Validity::NotCheckable,
        };
        let alone = Selection {
            items: vec![&longest_identifier],
            ..Selection::default()
        };
        section_fits(&alone, SECTION_BYTES)
    }

    fn insert(&self, db: &Connection, project: i64) -> Result<(i64, Option<i64>)> {
        let active: i64 = db.query_row(
            "SELECT count(*) FROM memory WHERE project_id=?",
            [project],
            |row| row.get(0),
        )?;
        // Memories never expire. A full project gives up the one saved or renewed longest ago.
        let evicted = if active >= MAX_ACTIVE {
            Some(db.query_row(
                "DELETE FROM memory WHERE id=(SELECT id FROM memory WHERE project_id=?
 ORDER BY renewed_at,id LIMIT 1) RETURNING id",
                [project],
                |row| row.get(0),
            )?)
        } else {
            None
        };
        let (kind, path) = self.scope.parts();
        db.execute(
            "INSERT INTO memory(project_id,scope,path,body,author,origin,expires_at)
 VALUES(?,?,?,?,?,?,?)",
            params![
                project,
                kind,
                path,
                self.body,
                self.author,
                self.origin,
                i64::MAX
            ],
        )?;
        Ok((db.last_insert_rowid(), evicted))
    }

    fn renew(&self, db: &Connection, id: i64) -> Result<()> {
        db.execute(
            "UPDATE memory SET renewed_at=unixepoch(),author=?,origin=? WHERE id=?",
            params![self.author, self.origin, id],
        )?;
        Ok(())
    }

    fn save(&self, db: &Connection, project: i64) -> Result<(i64, &'static str, Option<i64>)> {
        let (kind, path) = self.scope.parts();
        let existing: Option<i64> = db
            .query_row(
                "SELECT id FROM memory WHERE project_id=? AND scope=? AND path=? AND body=?",
                params![project, kind, path, self.body],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(replaced) = self.replaces.filter(|id| Some(*id) != existing) {
            delete(db, project, replaced)?;
        }
        let (id, state, evicted) = if let Some(id) = existing {
            if self.fragments.is_empty()
                && db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM memory_fragment WHERE memory_id=?)",
                    [id],
                    |row| row.get::<_, bool>(0),
                )?
            {
                return Err(say!(
                    "Cite the evidence again to renew this memory",
                    "Vuelve a citar la evidencia para renovar este recuerdo"
                )
                .into());
            }
            self.renew(db, id)?;
            (id, "renewed", None)
        } else {
            let (id, evicted) = self.insert(db, project)?;
            (id, "saved", evicted)
        };
        if !self.fragments.is_empty() {
            db.execute("DELETE FROM memory_fragment WHERE memory_id=?", [id])?;
        }
        for (path, literal) in &self.fragments {
            db.execute(
                "INSERT INTO memory_fragment VALUES(?,?,?)",
                params![id, path, literal],
            )?;
        }
        Ok((id, state, evicted))
    }
}

pub fn remember(repo: &Repo, db: &mut Store, args: Remember, json: bool) -> Result<String> {
    if let Some(ticket) = &args.capture {
        return crate::capture::save(
            repo,
            db,
            crate::capture::Request {
                ticket,
                session: args.session.as_deref().ok_or("missing_session")?,
                turn: args.turn.as_deref().ok_or("missing_turn")?,
                text: &args.body,
            },
            json,
        );
    }
    let session = args.session.clone();
    let from_agent = args.client.is_some();
    let new = NewMemory::from_arguments(repo, args)?;
    if !new.deliverable() {
        return Err("memory_too_long".into());
    }
    let project = db.project;
    if from_agent && let Some(id) = new.replaces {
        let mut stored = load(&db.db, project)?;
        observe(&mut FragmentReader::new(repo), &mut stored, |m| m.id == id);
        let doubtful = stored.iter().any(|entry| {
            entry.memory.id == id && matches!(entry.memory.validity, Validity::NeedsReview(_))
        });
        if !doubtful || new.fragments.is_empty() {
            return Err(say!(
                "Only a memory whose evidence changed can be replaced, and with new evidence. A person can delete the others with memphia memories --delete",
                "Solo se puede reemplazar un recuerdo cuya evidencia cambió, y con evidencia nueva. Una persona puede borrar los demás con memphia memories --delete"
            )
            .into());
        }
    }
    let hint = crate::capture::hint_digest(repo, &new.body)?;
    let transaction = db
        .db
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(hash) = hint {
        crate::capture::check_hint(&transaction, project, &hash)?;
    }
    let (id, state, evicted) = new.save(&transaction, project)?;
    mark_saved(&transaction, project, repo, session.as_deref())?;
    crate::review::saved(&transaction, session.as_deref().unwrap_or_default())?;
    let mut stored = load(&transaction, project)?;
    transaction.commit()?;
    observe(&mut FragmentReader::new(repo), &mut stored, |m| {
        m.id != id && m.scope == new.scope
    });
    let siblings: Vec<_> = stored
        .into_iter()
        .map(|entry| entry.memory)
        .filter(|memory| {
            memory.id != id
                && memory.scope == new.scope
                && !matches!(memory.validity, Validity::NeedsReview(_))
        })
        .take(MAX_SIBLINGS)
        .collect();
    let mut lines = vec![format!("m{id} {state} · {}", scope_label(&new.scope))];
    if let Some(old) = evicted {
        lines.push(text!(
            "Capacity reached. Removed hint m{old}.",
            "Capacidad agotada. Retirada la pista m{old}."
        ));
    }
    if !siblings.is_empty() {
        lines.push(
            if from_agent {
                say!(
                    "Same scope. Unverified hints.",
                    "Mismo ámbito. Pistas sin verificar."
                )
            } else {
                say!(
                    "Same scope. To replace one, use --replace ID:",
                    "Mismo ámbito. Para sustituir uno, usa --replace ID:"
                )
            }
            .into(),
        );
        lines.extend(siblings.iter().map(|m| format!("- m{} {}", m.id, m.body)));
    }
    let same_scope: Vec<_> = siblings
        .iter()
        .map(|memory| json!({"id":memory.id,"body":memory.body}))
        .collect();
    Ok(display(
        json,
        json!({"id":id,"state":state,"same_scope":same_scope,"evicted":evicted.map(|n|format!("m{n}"))}),
        lines.join("\n"),
    ))
}

pub fn memories(repo: &Repo, db: &Store, args: Memories, json: bool) -> Result<String> {
    if let Some(id) = args.delete {
        delete(&db.db, db.project, id)?;
        return Ok(display(
            json,
            json!({"id":id,"state":"deleted"}),
            text!("m{id} deleted", "m{id} borrado"),
        ));
    }
    let mut stored = load(&db.db, db.project)?;
    observe(&mut FragmentReader::new(repo), &mut stored, |_| true);
    let mut lines = vec![];
    let mut items = vec![];
    for entry in &stored {
        let memory = &entry.memory;
        let (scope, path) = memory.scope.parts();
        lines.push(text!(
            "m{} [{} · {}] {}\n  origin {:?}",
            "m{} [{} · {}] {}\n  origen {:?}",
            memory.id,
            scope_label(&memory.scope),
            memory.validity.name(),
            memory.body,
            entry.origin
        ));
        let evidence: Vec<_> = entry
            .fragments
            .iter()
            .map(|(path, literal)| json!({"path":path,"literal":literal}))
            .collect();
        items.push(json!({
            "id":memory.id,"scope":scope,"path":path,"body":memory.body,
            "validity":memory.validity.name(),"issue":memory.validity.issue(),
            "evidence":evidence,"origin":entry.origin
        }));
    }
    if lines.is_empty() {
        lines.push(say!("No memories.", "Sin recuerdos.").into());
    }
    Ok(display(json, json!({"items":items}), lines.join("\n")))
}

pub fn draft_rule(db: &Store, id: i64) -> Result<Revision> {
    let entry = load(&db.db, db.project)?
        .into_iter()
        .find(|entry| entry.memory.id == id)
        .ok_or("memory_not_found")?;
    let (scope, path) = entry.memory.scope.parts();
    let mut draft = Revision::draft();
    draft.bindings = vec![(scope.into(), path.into())];
    draft.body = entry.memory.body;
    draft.fragments = entry.fragments;
    draft.origin = format!("memory m{id}");
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_renewal_or_deletion_invalidates_snapshot() {
        let make = |literal: &str| StoredMemory {
            memory: Memory {
                id: 1,
                scope: Scope::Project,
                body: "dato".into(),
                validity: Validity::Current,
            },
            fragments: vec![("demo.rs".into(), literal.to_owned())],
            origin: String::new(),
        };
        let observed = [make("previo")];
        assert!(same_snapshot(&observed, &[make("previo")]));
        assert!(!same_snapshot(&observed, &[]));
        assert!(!same_snapshot(&observed, &[make("nuevo")]));
    }

    #[test]
    fn accepts_identifiers_with_or_without_prefix() {
        assert_eq!(memory_id("m12"), Ok(12));
        assert_eq!(memory_id("12"), Ok(12));
        for invalid in ["", "m", "m0", "-1", "mm1", "x"] {
            assert!(memory_id(invalid).is_err(), "{invalid}");
        }
    }
}
