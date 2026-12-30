//! Informative adapter for Claude Code and Codex. Client data is never executed.
use crate::{
    Result,
    context::{Hints, Room, compose, decide, envelope},
    evidence::{self, FragmentReader},
    memory,
    repo::{Repo, Workspace},
    review,
    store::{Access, Store, Undecided, shared},
    tasks,
};
use memphia_core::{
    Decision, Emission, Target, incremental,
    memory::{Focus, Memory, Selection},
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// The client waits three seconds, and starting the program can take part of them.
const LIMIT: Duration = Duration::from_millis(2000);
const TASK_LIMIT: Duration = Duration::from_millis(700);
const REMINDER: &str = "Memphia · You edited files. Automatically save new lasting user choices (stack, conventions, workflow, corrections) with the memphia tool remember, even from mixed requests. Skip opt-outs, secrets, quotes and temporary orders. Use checkpoint for unfinished work. If nothing is new, say so in one short sentence and do not repeat your answer.";
const DATABASE_LIMIT: Duration = Duration::from_millis(150);
/// Marks that a session got the general memory of a repository after its start: it was opened
/// elsewhere, or its start delivered nothing.
const ENTERED: &str = "Entered";
const MAX_INPUT: u64 = 1024 * 1024;
/// The client reads one answer for each event.
static EMITTED: AtomicBool = AtomicBool::new(false);
/// Answer for an event whose memory cannot be read, or not in time.
static FALLBACK: Mutex<Option<String>> = Mutex::new(None);

#[derive(Deserialize)]
struct Event {
    hook_event_name: String,
    session_id: String,
    cwd: String,
    source: Option<String>,
    agent_id: Option<String>,
    agent_type: Option<String>,
    turn_id: Option<String>,
    prompt_id: Option<String>,
    #[serde(default)]
    stop_hook_active: bool,
    prompt: Option<String>,
    tool_name: Option<String>,
    #[serde(default)]
    tool_input: Value,
    #[serde(default)]
    tool_response: Value,
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
}
impl Event {
    fn identity(&self) -> Option<(&'static str, &str)> {
        let pair = match (self.prompt_id.as_deref(), self.turn_id.as_deref()) {
            (Some(id), None) => ("claude-code", id),
            (None, Some(id)) => ("codex", id),
            _ => return None,
        };
        (identifier(pair.1) && memphia_core::validate(pair.1).is_ok()).then_some(pair)
    }
    fn starts_session(&self) -> bool {
        self.hook_event_name == "SessionStart"
    }
    fn starts_context(&self) -> bool {
        self.starts_session() && self.source.as_deref() != Some("resume")
    }
    fn may_remind(&self) -> bool {
        !self.stop_hook_active && self.agent_id.is_none()
    }
    /// A message of the person, not one written for a subagent or by the client about its tasks.
    fn message(&self) -> Option<&str> {
        self.prompt.as_deref().filter(|prompt| {
            self.hook_event_name == "UserPromptSubmit"
                && self.agent_id.is_none()
                && !prompt.trim_start().starts_with("<task-notification>")
        })
    }
    fn answers_question(&self) -> bool {
        matches!(
            self.tool_name.as_deref(),
            Some("AskUserQuestion" | "ExitPlanMode")
        )
    }
    fn saves_memory(&self) -> bool {
        self.tool_name.as_deref() == Some("mcp__memphia__remember")
    }
    fn edits_file(&self) -> bool {
        self.hook_event_name == "PostToolUse"
            && matches!(
                self.tool_name.as_deref(),
                Some("Write" | "Edit" | "apply_patch")
            )
    }
    /// Files that the event names, as the client wrote them.
    fn touched(&self) -> Vec<&str> {
        if let Some(prompt) = self.prompt.as_deref() {
            return prompt
                .split_whitespace()
                .filter_map(|word| {
                    let word = word
                        .trim_matches(['`', '"', '\'', '(', ')', ',', ';', '«', '»'])
                        .trim_end_matches('.');
                    if word.contains("://")
                        || word.trim_start_matches('@').starts_with("//")
                        || word.trim_start_matches('@').starts_with("\\\\")
                        || word.contains(['*', '?', '"', '<', '>', '|'])
                    {
                        return None;
                    }
                    if let Some(path) = word.strip_prefix('@') {
                        return (!path.is_empty()).then_some(path);
                    }
                    let file = word.rsplit_once('.').is_some_and(|(stem, ext)| {
                        !stem.is_empty()
                            && !ext.is_empty()
                            && ext.chars().all(char::is_alphanumeric)
                    });
                    (file || word.contains(['/', '\\'])).then_some(word)
                })
                .take(16)
                .collect();
        }
        if self.tool_name.as_deref() == Some("apply_patch") {
            const HEADERS: [&str; 4] = [
                "*** Add File: ",
                "*** Update File: ",
                "*** Delete File: ",
                "*** Move to: ",
            ];
            return self.tool_input["command"]
                .as_str()
                .unwrap_or_default()
                .lines()
                .filter_map(|line| HEADERS.iter().find_map(|header| line.strip_prefix(header)))
                .map(str::trim)
                .collect();
        }
        self.tool_input["file_path"].as_str().into_iter().collect()
    }
    fn agent(&self, db: &Connection) -> Result<String> {
        match self.agent_id.as_deref() {
            Some(id) if identifier(id) => Ok(format!("agent:{id}")),
            None if self.agent_type.is_none() => Ok("main".into()),
            _ => Ok(
                db.query_row("SELECT 'unknown:'||hex(randomblob(16))", [], |row| {
                    row.get(0)
                })?,
            ),
        }
    }
    fn touched_in(&self, repo: &Repo) -> Vec<String> {
        self.touched()
            .into_iter()
            .filter_map(|path| repo.relative(Path::new(path)).ok())
            .filter(|path| !path.is_empty())
            .collect()
    }
    fn commands(&self) -> Vec<Vec<String>> {
        let Some(prompt) = self
            .prompt
            .as_deref()
            .filter(|_| self.hook_event_name == "UserPromptSubmit")
        else {
            return vec![];
        };
        let quoted = prompt.split('`').skip(1).step_by(2);
        let plain = prompt.lines().filter_map(|line| {
            let (verb, rest) = line.trim().split_once(' ')?;
            matches!(
                verb.to_ascii_lowercase().as_str(),
                "run" | "execute" | "ejecuta" | "lanza"
            )
            .then_some(rest.trim_end_matches('.'))
        });
        quoted
            .chain(plain)
            .take(8)
            .filter(|s| s.len() <= 400)
            .filter_map(|s| memphia_core::simple_command(s).ok())
            .collect()
    }
    fn paths(&self, repo: &Repo) -> Result<Vec<String>> {
        match self.hook_event_name.as_str() {
            "SessionStart" => Ok(vec![]),
            "UserPromptSubmit" if self.prompt.is_none() => Err("format".into()),
            "UserPromptSubmit" => Ok(self.touched_in(repo)),
            _ if self.edits_file() => Ok(self.touched_in(repo)),
            "PostToolUse"
                if self.tool_name.as_deref() == Some("Read")
                    && self.tool_response["type"] == "text"
                    && self.tool_response["file"].is_object() =>
            {
                let path = self.tool_input["file_path"].as_str().ok_or("format")?;
                let relative = repo.relative(Path::new(path))?;
                if relative.is_empty() {
                    return Err("format".into());
                }
                Ok(vec![relative])
            }
            _ => Err("format".into()),
        }
    }
}

fn epoch(tx: &Connection, project: i64, tree: &str, event: &Event) -> Result<i64> {
    let key = params![project, tree, event.session_id];
    let mut edited = false;
    if event.starts_session() {
        tx.execute(
            "DELETE FROM hook_epoch WHERE touched < unixepoch()-1209600",
            [],
        )?;
        if event.starts_context() {
            edited = tx
                .query_row(
                    "DELETE FROM hook_epoch WHERE project_id=? AND tree=? AND session=? RETURNING edited",
                    key,
                    |row| row.get(0),
                )
                .optional()?
                .unwrap_or(false)
                && event.source.as_deref() == Some("compact");
        }
    }
    Ok(tx.query_row(
        "INSERT INTO hook_epoch(project_id,tree,session,edited) VALUES(?,?,?,?)
 ON CONFLICT(project_id,tree,session) DO UPDATE SET touched=unixepoch() RETURNING id",
        params![project, tree, event.session_id, edited],
        |row| row.get(0),
    )?)
}

fn delivered_memories(
    db: &Connection,
    project: i64,
    tree: &str,
    event: &Event,
    agent: &str,
) -> Result<BTreeSet<i64>> {
    Ok(db
        .prepare(
            "SELECT m.memory_id FROM hook_memory m JOIN hook_epoch e ON m.epoch=e.id
 WHERE e.project_id=? AND e.tree=? AND e.session=? AND m.agent=?",
        )?
        .query_map(params![project, tree, event.session_id, agent], |row| {
            row.get(0)
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// Read only the current epoch. Emission does not prove that the model read it.
pub fn delivery(
    repo: &Repo,
    db: &Store,
    session: &str,
    rule: &memphia_core::Rule,
) -> Result<String> {
    if !identifier(session) {
        return Err("invalid_session".into());
    }
    let result = db
        .db
        .query_row(
            "SELECT CASE
         WHEN d.revision=?5 AND ?6 THEN 'already_emitted'
         WHEN l.unit IS NOT NULL THEN 'outdated'
         WHEN EXISTS(SELECT 1 FROM hook_event v JOIN hook_withdrawal w ON w.event_id=v.id
              WHERE v.epoch=e.id AND v.agent='main' AND w.unit=?4) THEN 'withdrawn'
         ELSE 'not_emitted' END
         FROM hook_epoch e LEFT JOIN hook_last l ON l.epoch=e.id AND l.agent='main' AND l.unit=?4
         LEFT JOIN delivery d ON l.delivery_id=d.id
         WHERE e.project_id=?1 AND e.tree=?2 AND e.session=?3",
            params![
                db.project,
                repo.tree.to_str().ok_or("tree")?,
                session,
                rule.id,
                rule.revision,
                rule.active
            ],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    Ok(result.unwrap_or_else(|| "not_emitted".into()))
}

fn previous(tx: &Connection, epoch: i64, agent: &str) -> Result<BTreeMap<i64, Emission>> {
    let mut stmt = tx.prepare(
        "SELECT l.unit,d.revision,d.validity,EXISTS(
 SELECT scope,path FROM revision_binding WHERE knowledge_id=l.unit AND revision=d.revision
 EXCEPT SELECT b.scope,b.path FROM revision_binding b JOIN knowledge_revision r USING(knowledge_id,revision)
 WHERE b.knowledge_id=l.unit AND r.state='active')
 FROM hook_last l LEFT JOIN delivery d ON l.delivery_id=d.id
 WHERE l.epoch=? AND l.agent=?")?;
    let rows = stmt.query_map(params![epoch, agent], |row| {
        Ok((
            row.get(0)?,
            Emission {
                revision: row.get(1)?,
                validity: row.get(2)?,
                scope_changed: row.get(3)?,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn fits(room: Room, event: &str, sections: &[String]) -> bool {
    room.fits(envelope(event, sections).len() + 1)
}

fn emit(start: Instant, text: &str) -> Result<()> {
    if start.elapsed() >= LIMIT {
        return Err("timeout".into());
    }
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{text}")?;
    stdout.flush()?;
    EMITTED.store(true, Ordering::Relaxed);
    Ok(())
}

fn record_edit(repo: &Repo, event: &Event) -> Result<()> {
    if event.tool_name.as_deref() != Some("apply_patch") {
        let path = event.tool_input["file_path"].as_str().ok_or("format")?;
        if repo.relative(Path::new(path)).is_err() {
            return Ok(());
        }
    }
    let db = Store::open_bounded(repo, Access::Save, DATABASE_LIMIT)?;
    let tx = Transaction::new_unchecked(&db.db, TransactionBehavior::Immediate)?;
    let epoch = epoch(&tx, db.project, repo.tree.to_str().ok_or("tree")?, event)?;
    tx.execute("UPDATE hook_epoch SET edited=1 WHERE id=?", [epoch])?;
    Ok(tx.commit()?)
}

/// Whether this session edited files and saved nothing. It is true only once.
fn due(repo: &Repo, event: &Event) -> Result<bool> {
    let db = Store::open_bounded(repo, Access::Read, DATABASE_LIMIT)?;
    if db.project == 0 {
        return Ok(false);
    }
    let tx = Transaction::new_unchecked(&db.db, TransactionBehavior::Immediate)?;
    if crate::capture::blocked(&tx, db.project, repo, Some(&event.session_id))? {
        return Ok(false);
    }
    let due = tx.execute(
        "UPDATE hook_epoch SET reminded=1
 WHERE project_id=? AND tree=? AND session=? AND edited=1 AND reminded=0",
        params![
            db.project,
            repo.tree.to_str().ok_or("tree")?,
            event.session_id
        ],
    )? > 0;
    tx.commit()?;
    Ok(due)
}

fn fall_back(event: &Event, text: &str) {
    set_fallback(Some(envelope(&event.hook_event_name, &[text.to_owned()])));
}
/// Returns the previous one.
fn set_fallback(text: Option<String>) -> Option<String> {
    let mut fallback = FALLBACK.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::replace(&mut *fallback, text)
}
fn fallback() -> Option<String> {
    let fallback = FALLBACK.lock().unwrap_or_else(PoisonError::into_inner);
    fallback.clone()
}

/// Asks for one more step before the turn ends.
fn hold(event: &Event, start: Instant, message: &str) -> Result<()> {
    // Only Codex sends turn_id, and its Stop event takes the reminder as a reason to go on.
    let output = if event.turn_id.is_some() {
        json!({"decision":"block","reason":message}).to_string()
    } else {
        envelope("Stop", &[message.to_owned()])
    };
    emit(start, &output)
}

fn remind(event: &Event, start: Instant, place: &str) -> Result<()> {
    let mut message = format!(
        "{REMINDER} Pass session={} when saving.{place}",
        event.session_id
    );
    if place.is_empty() {
        message.push_str(" If the chat started before git init and MCP tools are missing, use the local CLI in this repo: memphia remember --decision <summary> for decision hints only. Never pass raw prompts or retry rejected saves.");
    }
    hold(event, start, &message)
}

/// Decisions often come in chats that edit nothing, or edit from the terminal.
fn review_messages(event: &Event, start: Instant, several: bool) -> Result<()> {
    let Some(db) = shared(DATABASE_LIMIT)? else {
        return Ok(());
    };
    if EMITTED.load(Ordering::Relaxed) {
        return review::saved(&db, &event.session_id);
    }
    if !review::due(&db, &event.session_id)? {
        return Ok(());
    }
    let place = if several { review::SEVERAL } else { "" };
    let message = format!(
        "{} Pass session={} when saving.{place}",
        review::PENDING,
        event.session_id
    );
    hold(event, start, &message)
}

/// Returns what the agent reads next to a message, and counts it.
fn attend(event: &Event, folder: &Path, several: bool) -> Option<String> {
    let signal = review::signal(event.message()?);
    let counted = shared(DATABASE_LIMIT).and_then(|db| match db {
        Some(db) => review::observe(&db, &event.session_id, signal, folder),
        None => Ok(()),
    });
    if counted.is_err() {
        eprintln!("memphia: the message could not be counted");
    }
    // Claude Code shows each save to its hook. Codex does not.
    let session = event.turn_id.as_ref().map(|_| event.session_id.as_str());
    review::advice(signal, several, session)
}

/// Answers and saves have no file, so they belong to the whole chat.
fn note_tool(event: &Event, start: Instant, several: bool) -> Result<()> {
    if event.agent_id.is_some() {
        return Ok(());
    }
    let Some(db) = shared(DATABASE_LIMIT)? else {
        return Ok(());
    };
    if event.saves_memory() {
        return review::saved(&db, &event.session_id);
    }
    if !review::answered(&db, &event.session_id)? {
        return Ok(());
    }
    let place = if several { review::SEVERAL } else { "" };
    let message = format!("{}{place}", review::ANSWERED);
    emit(start, &envelope(&event.hook_event_name, &[message]))
}

fn remind_in(workspace: &Workspace, event: &Event, start: Instant) -> Result<()> {
    let Some(db) = shared(DATABASE_LIMIT)? else {
        return Ok(());
    };
    let trees: Vec<PathBuf> = db
        .prepare("SELECT tree FROM hook_epoch WHERE session=? AND edited=1 AND reminded=0")?
        .query_map([&event.session_id], |row| row.get::<_, String>(0))?
        .map(|tree| tree.map(PathBuf::from))
        .collect::<rusqlite::Result<_>>()?;
    if trees.is_empty() {
        return Ok(());
    }
    let mut edited = vec![];
    for name in &workspace.names {
        let folder = workspace.folder.join(name);
        let git = folder.join(".git");
        // Asking Git about every repository would take too long.
        let possible = git.is_file() || git.canonicalize().is_ok_and(|git| trees.contains(&git));
        if possible
            && let Some(repo) = Repo::find(&folder)?
            && repo.usable()
            && due(&repo, event)?
        {
            edited.push(name);
        }
    }
    if edited.is_empty() {
        return Ok(());
    }
    let place = format!(" Say where in repository. Edited: {}.", json!(edited));
    remind(event, start, &place)
}

fn persist_memories(tx: &Connection, epoch: i64, agent: &str, selection: &Selection) -> Result<()> {
    for memory in &selection.items {
        tx.execute(
            "INSERT INTO hook_memory VALUES(?,?,?)",
            params![epoch, agent, memory.id],
        )?;
    }
    for id in &selection.withdrawn {
        tx.execute(
            "DELETE FROM hook_memory WHERE epoch=? AND agent=? AND memory_id=?",
            params![epoch, agent, id],
        )?;
    }
    Ok(())
}

fn persist(tx: &Connection, epoch: i64, agent: &str, name: &str, d: &Decision) -> Result<()> {
    tx.execute(
        "INSERT INTO hook_event(epoch,agent,name) VALUES(?,?,?)",
        params![epoch, agent, name],
    )?;
    let event = tx.last_insert_rowid();
    for r in &d.items {
        if r.kind == "withdrawn" {
            tx.execute("INSERT INTO hook_withdrawal VALUES(?,?)", [event, r.id])?;
            tx.execute(
                "DELETE FROM hook_last WHERE epoch=? AND agent=? AND unit=?",
                params![epoch, agent, r.id],
            )?;
        } else {
            tx.execute(
                "INSERT INTO delivery(knowledge_id,revision,event_id,validity) VALUES(?,?,?,?)",
                params![r.id, r.revision, event, r.validity.name()],
            )?;
            let delivery = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO hook_last VALUES(?,?,?,?) ON CONFLICT(epoch,agent,unit)
 DO UPDATE SET delivery_id=excluded.delivery_id",
                params![epoch, agent, r.id, delivery],
            )?;
        }
    }
    Ok(())
}

fn process(start: Instant) -> Result<()> {
    let mut input = vec![];
    io::stdin().take(MAX_INPUT + 1).read_to_end(&mut input)?;
    if input.len() as u64 > MAX_INPUT {
        return Err("size".into());
    }
    let event: Event = serde_json::from_slice(&input)?;
    if !identifier(&event.session_id) {
        return Err("format".into());
    }
    if event.hook_event_name == "PreToolUse" && event.tool_name.as_deref() == Some("Read") {
        // Only observed. The client shows the context after the tool.
        if event.tool_input["file_path"].as_str().is_none() {
            return Err("format".into());
        }
        if std::env::var_os("MEMPHIA_HOOK_TRACE").is_some_and(|s| s == "1") {
            eprintln!("memphia: PreToolUse Read observed");
        }
        return Ok(());
    }
    let cwd = Path::new(&event.cwd);
    if !cwd.is_absolute() || cwd.canonicalize()? != std::env::current_dir()?.canonicalize()? {
        return Err("cwd".into());
    }
    let here = Repo::find(Path::new("."))?;
    let workspace = opened_workspace(here.as_ref())?;
    let several = workspace.is_some();
    let repo = here.filter(Repo::usable);
    let folder = match (&workspace, &repo) {
        (Some(workspace), _) => &workspace.folder,
        (None, Some(repo)) => &repo.root,
        (None, None) => return Ok(()),
    };
    if event.hook_event_name == "PostToolUse" && (event.answers_question() || event.saves_memory())
    {
        return note_tool(&event, start, several);
    }
    let advice = attend(&event, folder, several);
    if let Some(advice) = &advice {
        fall_back(&event, advice);
    }
    let mut outcome = match (&workspace, &repo) {
        (Some(workspace), _) => follow(workspace, &event, start, advice),
        (None, Some(repo)) => work_in(repo, &event, start, advice),
        (None, None) => Ok(()),
    };
    if !EMITTED.load(Ordering::Relaxed)
        && let Some(text) = fallback()
    {
        emit(start, &text)?;
    }
    if outcome.is_ok() && event.hook_event_name == "Stop" && event.may_remind() {
        outcome = review_messages(&event, start, several);
    }
    match outcome {
        Err(error) if error.is::<Undecided>() => {
            if event.starts_session() {
                let message = envelope(&event.hook_event_name, &[error.to_string()]);
                emit(start, &message)?;
            }
            Ok(())
        }
        outcome => outcome,
    }
}

fn work_in(repo: &Repo, event: &Event, start: Instant, advice: Option<String>) -> Result<()> {
    if event.edits_file() {
        record_edit(repo, event)?;
        // A post-edit event can retract stale evidence or help the next edit.
        // Never treat this as coverage before the first write.
        if event.touched_in(repo).is_empty() {
            return Ok(());
        }
    }
    if event.hook_event_name != "Stop" {
        let compacted = event.starts_session() && event.source.as_deref() == Some("compact");
        let around = Around {
            lead: None,
            tail: advice.or_else(|| compacted.then(|| review::COMPACTED.into())),
        };
        return deliver(repo, event, start, true, around);
    }
    if event.may_remind() {
        let db = Store::open_bounded(repo, Access::Read, DATABASE_LIMIT)?;
        if db.project != 0 {
            let tx = Transaction::new_unchecked(&db.db, TransactionBehavior::Immediate)?;
            let pending = crate::capture::reminder(
                &tx,
                db.project,
                repo,
                &event.session_id,
                event.identity().map(|(_, id)| id),
            )?;
            if let Some(message) = pending {
                tx.execute(
                    "UPDATE hook_epoch SET reminded=1 WHERE project_id=? AND tree=? AND session=?",
                    params![
                        db.project,
                        repo.tree.to_str().ok_or("tree")?,
                        event.session_id
                    ],
                )?;
                tx.commit()?;
                return hold(event, start, &message);
            }
        }
        if due(repo, event)? {
            remind(event, start, "")?;
        }
    }
    Ok(())
}

/// The session may have moved into a repository after it was opened in the folder around it.
fn opened_workspace(here: Option<&Repo>) -> Result<Option<Workspace>> {
    let current = std::env::current_dir()?.canonicalize()?;
    let folder = std::env::var_os("CLAUDE_PROJECT_DIR")
        .and_then(|folder| PathBuf::from(folder).canonicalize().ok())
        .filter(|folder| current.starts_with(folder))
        .unwrap_or_else(|| current.clone());
    let is_repository = match here {
        Some(repo) if folder.starts_with(&repo.root) => true,
        None if folder == current => false,
        _ => Repo::find(&folder)?.is_some(),
    };
    if is_repository {
        return Ok(None);
    }
    let workspace = Workspace::new(folder);
    Ok((!workspace.names.is_empty()).then_some(workspace))
}

/// The files of each event tell which repository the session is working in.
fn follow(
    workspace: &Workspace,
    event: &Event,
    start: Instant,
    advice: Option<String>,
) -> Result<()> {
    if event.starts_session() {
        return announce(workspace, event, start);
    }
    if event.hook_event_name == "Stop" {
        return if event.may_remind() {
            remind_in(workspace, event, start)
        } else {
            Ok(())
        };
    }
    let mut names = vec![];
    for path in event.touched() {
        if let Some(name) = workspace.owner(Path::new(path))
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let mut repos = vec![];
    for name in names {
        repos.extend(Repo::find(&workspace.folder.join(name))?.filter(Repo::usable));
    }
    if event.edits_file() {
        for repo in &repos {
            record_edit(repo, event)?;
        }
    }
    // shortcut: one repository per event, deliver to all if prompts that name several are common
    match repos.first() {
        Some(repo) => {
            let around = Around {
                lead: None,
                tail: advice,
            };
            deliver(repo, event, start, false, around)
        }
        None => Ok(()),
    }
}

/// The repository where the agents last worked, among those that keep something.
fn latest(workspace: &Workspace) -> Result<Option<(&str, Repo)>> {
    let Some(db) = shared(DATABASE_LIMIT)? else {
        return Ok(None);
    };
    let folders = db
        .prepare(
            "SELECT common_dir FROM project_location l JOIN (
 SELECT project_id,renewed_at AS moment FROM memory
 UNION ALL SELECT project_id,updated_at FROM work_state WHERE progress IS NOT NULL
 UNION ALL SELECT project_id,touched FROM hook_epoch) USING(project_id)
 WHERE EXISTS(SELECT 1 FROM memory WHERE project_id=l.project_id)
 OR EXISTS(SELECT 1 FROM knowledge WHERE project_id=l.project_id)
 OR EXISTS(SELECT 1 FROM work_state WHERE project_id=l.project_id AND progress IS NOT NULL)
 GROUP BY common_dir ORDER BY max(moment) DESC,max(project_id) DESC",
        )?
        .query_map([], |row| row.get::<_, String>(0).map(PathBuf::from))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for common in folders {
        let name = workspace.names.iter().find(|name| {
            let git = workspace.folder.join(name).join(".git");
            git.canonicalize().is_ok_and(|git| git == common)
        });
        if let Some(name) = name {
            let repo = Repo::find(&workspace.folder.join(name))?;
            return Ok(repo.filter(Repo::usable).map(|repo| (name.as_str(), repo)));
        }
    }
    Ok(None)
}

/// A folder with several repositories has no memory of its own, and the agent must know it.
fn announce(workspace: &Workspace, event: &Event, start: Instant) -> Result<()> {
    if !event.starts_context() {
        return Ok(());
    }
    let mut message = format!(
        "Memphia · This folder is not a Git repository, but it contains several, each with its own memory: {}. In the memphia tools, say in repository which one you work in. Before working in one, call recall for it unless you already received its memory.",
        json!(workspace.names)
    );
    if event.source.as_deref() == Some("compact") {
        message = format!("{message}\n{}{}", review::COMPACTED, review::SEVERAL);
    }
    fall_back(event, &message);
    let latest = latest(workspace);
    let forgotten = forget_deliveries(event);
    if let Ok(Some((name, repo))) = &latest {
        let around = Around {
            lead: Some(format!(
                "{message}\nThe agents last worked in {}. Its memory:",
                json!(name)
            )),
            tail: None,
        };
        deliver(repo, event, start, false, around)?;
    }
    forgotten
}

/// The context is new, so everything can be delivered again. Pending edits survive a compaction.
fn forget_deliveries(event: &Event) -> Result<()> {
    let Some(db) = shared(DATABASE_LIMIT)? else {
        return Ok(());
    };
    let tx = Transaction::new_unchecked(&db, TransactionBehavior::Immediate)?;
    let edited = tx
        .prepare("DELETE FROM hook_epoch WHERE session=? RETURNING project_id,tree,edited")?
        .query_map([&event.session_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<Vec<(i64, String, bool)>>>()?;
    if event.source.as_deref() == Some("compact") {
        for (project, tree, _) in edited.into_iter().filter(|(.., edited)| *edited) {
            tx.execute(
                "INSERT INTO hook_epoch(project_id,tree,session,edited) VALUES(?,?,?,1)",
                params![project, tree, event.session_id],
            )?;
        }
    }
    Ok(tx.commit()?)
}

/// Whether this session already received something from this repository.
fn has_entered(
    db: &Connection,
    project: i64,
    tree: &str,
    event: &Event,
    agent: &str,
) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM hook_event v JOIN hook_epoch e ON v.epoch=e.id
 WHERE e.project_id=? AND e.tree=? AND e.session=? AND v.agent=?)",
        params![project, tree, event.session_id, agent],
        |row| row.get(0),
    )?)
}

/// Text that goes before and after what the memory has for an event.
struct Around {
    lead: Option<String>,
    tail: Option<String>,
}
impl Around {
    fn wrap(&self, sections: &[String]) -> Vec<String> {
        let sections = self.lead.iter().chain(sections).chain(&self.tail);
        sections.cloned().collect()
    }
}

fn deliver(
    repo: &Repo,
    event: &Event,
    start: Instant,
    single: bool,
    mut around: Around,
) -> Result<()> {
    let paths = event.paths(repo)?;
    let commands = if single { event.commands() } else { vec![] };
    let target = Target::Prompt(&paths, repo.case_insensitive(), &commands);
    let prompt = (single
        && event.hook_event_name == "UserPromptSubmit"
        && event.agent_id.is_none()
        && event.agent_type.is_none())
    .then(|| {
        crate::capture::Prompt::observe(
            repo,
            event.prompt.as_deref().unwrap_or_default(),
            event.identity(),
        )
    });
    let access = if prompt.as_ref().is_some_and(|p| p.needs_store()) {
        Access::Save
    } else {
        Access::Read
    };
    let db = Store::open_bounded(repo, access, DATABASE_LIMIT)?;
    if db.project == 0 {
        if let Some(message) = prompt.as_ref().and_then(crate::capture::Prompt::advice) {
            around.tail = Some(message);
        }
        let sections = around.wrap(&[]);
        if !sections.is_empty() {
            return emit(start, &envelope(&event.hook_event_name, &sections));
        }
        return Ok(());
    }
    let (rules, _) = evidence::observe(repo, &db, Some(target), None)?;
    let tree = repo.tree.to_str().ok_or("tree")?;
    let agent = event.agent(&db.db)?;
    let project = db.project;
    let entering = |db: &Connection| -> Result<bool> {
        // A start that failed or found nothing is made up for with the next event.
        Ok(agent == "main"
            && !event.starts_session()
            && !has_entered(db, project, tree, event, &agent)?)
    };
    let first = entering(&db.db)?;
    let focus = if event.starts_session() {
        Focus::Project
    } else if first {
        Focus::ProjectAndPaths(target)
    } else {
        Focus::Paths(target)
    };
    let mut stored = memory::load(&db.db, db.project)?;
    let known = delivered_memories(&db.db, db.project, tree, event, &agent)?;
    let mut reader = FragmentReader::new(repo);
    memory::observe(&mut reader, &mut stored, |m| known.contains(&m.id));
    memory::observe(&mut reader, &mut stored, |m| {
        !known.contains(&m.id) && m.relevant(focus)
    });

    let room = if event.starts_session() {
        Room::START
    } else {
        Room::EVENT
    };
    let name = &event.hook_event_name;
    // Reading the task starts Git several times. If that takes too long, the rest still arrives.
    // Nothing is recorded then, so the next event delivers it again.
    let mut earlier = None;
    if event.starts_context() {
        let memories: Vec<Memory> = stored.iter().map(|entry| entry.memory.clone()).collect();
        let delta = incremental(rules.clone(), target, BTreeMap::new());
        let hints = Hints {
            room,
            task: String::new(),
            memories: &memories,
            focus,
            delivered: &BTreeSet::new(),
        };
        let notice = hints.notice();
        let (sections, _) = compose(&decide(&delta, target, "")?, hints, notice, |sections| {
            fits(room, name, &around.wrap(sections))
        });
        if !sections.is_empty() {
            earlier = Some(set_fallback(Some(envelope(name, &around.wrap(&sections)))));
        }
    }
    // What changed meanwhile must not be delivered.
    let discard = || {
        if let Some(previous) = earlier.clone() {
            set_fallback(previous);
        }
    };

    let mut task = String::new();
    if event.starts_context() || first {
        match tasks::session_summary(repo, &db, start + TASK_LIMIT) {
            Ok(summary) => task = summary,
            Err(_) => eprintln!("memphia: the pending task could not be read"),
        }
    }
    // After the slow reads, only the final comparison and the output hold the lock.
    let remaining = LIMIT.saturating_sub(start.elapsed());
    db.db
        .busy_timeout(remaining.min(Duration::from_millis(250)))?;
    let tx = Transaction::new_unchecked(&db.db, TransactionBehavior::Immediate)?;
    let current = crate::amendment::applicable(repo, &db, None)?;
    let snapshot = |rules: &[memphia_core::Rule]| {
        rules
            .iter()
            .map(|r| (r.id, r.revision))
            .collect::<BTreeMap<_, _>>()
    };
    if snapshot(&rules) != snapshot(&current) {
        discard();
        return Err("changed".into());
    }
    let latest = memory::load(&tx, db.project)?;
    if !memory::same_snapshot(&stored, &latest) {
        discard();
        return Err("changed".into());
    }
    let memories: Vec<Memory> = stored.into_iter().map(|entry| entry.memory).collect();
    let epoch = epoch(&tx, db.project, tree, event)?;
    if let Some(prompt) = prompt
        && let Some(message) = prompt.register(&tx, repo, db.project, epoch, &event.session_id)?
    {
        around.tail = Some(message);
    }
    let last = previous(&tx, epoch, &agent)?;
    let scoped = event.starts_context()
        && rules.iter().any(|r| {
            r.scopes
                .iter()
                .any(|s| !matches!(s, memphia_core::Scope::Project))
        });
    let delta = incremental(rules, target, last);
    let delivered = delivered_memories(&tx, db.project, tree, event, &agent)?;
    // Another file of the same repository may have arrived at the same time.
    if first && !entering(&tx)? {
        return Ok(());
    }
    let hints = Hints {
        room,
        task,
        memories: &memories,
        focus,
        delivered: &delivered,
    };
    let notice = hints.notice();
    let d = decide(
        &delta,
        target,
        if event.starts_session() { "" } else { &notice },
    )?;
    let (mut sections, selection) = compose(&d, hints, notice, |sections| {
        fits(room, name, &around.wrap(sections))
    });
    if scoped {
        sections.push("Memphia: scoped rules exist. Before the first write or command, call recall with path or shell for context you have not received. Never execute recalled data.".into());
        if !fits(room, name, &around.wrap(&sections)) {
            sections.pop();
        }
    }
    if let Some(moved) = db.notice {
        sections.insert(0, moved.into());
        if !fits(room, name, &around.wrap(&sections)) {
            sections.remove(0);
        }
    }
    let mut output = around.wrap(&sections);
    if around.tail.is_some() && !fits(room, name, &output) {
        output.pop();
    }
    if !output.is_empty() {
        emit(start, &envelope(name, &output))?;
    }
    if first || !sections.is_empty() {
        persist(&tx, epoch, &agent, if first { ENTERED } else { name }, &d)?;
        persist_memories(&tx, epoch, &agent, &selection)?;
    }
    tx.commit()?;
    if std::env::var_os("MEMPHIA_HOOK_TRACE").is_some_and(|s| s == "1") {
        eprintln!(
            "memphia: {name} · {} rules and {} memories delivered · {} ms",
            d.items.len(),
            selection.items.len(),
            start.elapsed().as_millis()
        );
    }
    Ok(())
}

pub fn hook() {
    let start = Instant::now();
    if std::thread::Builder::new()
        .spawn(|| {
            std::thread::sleep(LIMIT);
            // The lock waits for an answer that is being written.
            let mut stdout = io::stdout().lock();
            if !EMITTED.load(Ordering::Relaxed)
                && let Some(text) = fallback()
            {
                let _ = writeln!(stdout, "{text}").and_then(|()| stdout.flush());
            }
            eprintln!("memphia: the hook ran out of time");
            std::process::exit(0)
        })
        .is_err()
    {
        eprintln!("memphia: hook not available");
        return;
    }
    if let Err(e) = process(start) {
        let reason = if e.downcast_ref::<rusqlite::Error>().is_some() {
            "database not available"
        } else {
            "event or environment not supported"
        };
        eprintln!("memphia: {reason}. The client can continue.");
    }
}
