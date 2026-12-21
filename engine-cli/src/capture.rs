//! A hook observes a turn. An agent may later identify an exact statement
//! from it. Neither side alone can activate a revision through remember.
use crate::amendment::{Snapshot, withhold};
use crate::{Result, display, memory, repo::Repo, store::Store};
use memphia_core::{
    Scope,
    capture::{Amendment, Duration, Intent, Modality, Origin, Retention, Statement},
    validate,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::json;

const INVALID: &str = "invalid_or_expired_capture";
const HINTS: &str = "Memphia: no reliable turn reference. Use remember with decision=true only for lasting unverified hints. Never save secrets.";

fn clean(text: &str) -> &str {
    text.trim().trim_end_matches('.').trim_end()
}

// Only a narrow set of independent project statements has unambiguous
// modality. Other language and scopes stay on the ordinary hint path.
fn statement(text: &str) -> Option<Statement<'_>> {
    let text = clean(text);
    let lower = text.to_lowercase();
    let (intent, modality) = [
        ("nunca ", Intent::Rule, Modality::Forbid),
        ("never ", Intent::Rule, Modality::Forbid),
        ("siempre ", Intent::Rule, Modality::Require),
        ("always ", Intent::Rule, Modality::Require),
        ("preferimos ", Intent::Decision, Modality::Prefer),
        ("we prefer ", Intent::Decision, Modality::Prefer),
        ("hemos decidido ", Intent::Decision, Modality::Prefer),
        ("we decided ", Intent::Decision, Modality::Prefer),
        (
            "los componentes nuevos deben ",
            Intent::Pattern,
            Modality::Require,
        ),
        ("new components must ", Intent::Pattern, Modality::Require),
    ]
    .into_iter()
    .find_map(|(prefix, intent, modality)| {
        lower
            .strip_prefix(prefix)
            .filter(|tail| !tail.trim().is_empty())
            .map(|_| (intent, modality))
    })?;
    Some(Statement {
        text,
        scope: &Scope::Project,
        intent,
        modality,
        duration: Duration::Lasting,
    })
}

fn digest(repo: &Repo, text: &str) -> Result<String> {
    repo.digest(clean(text).as_bytes())
        .map_err(|_| "capture_digest_failed".into())
}

pub enum Prompt<'a> {
    Other,
    Mixed,
    Blocked,
    Hints,
    Direct {
        client: &'static str,
        turn: &'a str,
        hashes: Vec<(String, &'static str, Option<Amendment>)>,
    },
}

impl<'a> Prompt<'a> {
    // A cue only asks the agent to evaluate the request. Never extract or
    // persist a clause here, and never issue a capture ticket on this path.
    fn indirect(text: &str, lower: &str) -> Self {
        if text.len() > 3200
            || lower.contains(['"', '«', '»', '“', '”', '`', '>', '<', '?', '¿'])
            || [
                "esta vez",
                "this time",
                "por ahora",
                "for now",
                "solo hoy",
                "today",
                "ejemplo:",
                "example:",
            ]
            .iter()
            .any(|term| lower.contains(term))
            || memphia_core::check_secrets(text).is_err()
        {
            return Self::Other;
        }
        let padded = format!(" {lower} ");
        if [
            " usaremos ",
            " vamos a usar ",
            " elegimos ",
            " apruebo ",
            " para todo el proyecto ",
            " de ahora en adelante ",
            " preferimos ",
            " we will use ",
            " we'll use ",
            " we chose ",
            " i approve ",
            " for this project ",
            " from now on ",
            " we prefer ",
        ]
        .iter()
        .any(|term| padded.contains(term))
        {
            Self::Mixed
        } else {
            Self::Other
        }
    }

    pub fn advice(&self) -> Option<String> {
        match self {
            Self::Hints => Some(HINTS.into()),
            Self::Mixed => Some("Memphia: if this user chose a lasting project convention, save a short decision hint now with remember (decision=true). If the MCP tool is absent, use the local CLI memphia remember --decision with one safely quoted summary argument. Skip temporary tasks, quotes, secrets, opt-outs, duplicates and rejected saves. Never copy raw prompts.".into()),
            _ => None,
        }
    }

    pub fn observe(repo: &Repo, text: &str, identity: Option<(&'static str, &'a str)>) -> Self {
        let lower = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if [
            "no guardes",
            "no lo guardes",
            "no guardéis",
            "no almacenes",
            "no registres",
            "no memorices",
            "no recuerdes",
            "do not save",
            "don't save",
            "don’t save",
            "don't remember",
            "don’t remember",
            "don't memorize",
            "do not memorize",
            "do not remember",
            "do not store",
            "don't store",
        ]
        .iter()
        .any(|term| lower.contains(term))
        {
            return Self::Blocked;
        }
        // A quotation or a surrounding instruction can change the meaning of
        // every sentence. Never extract a substring from such a turn.
        let scope = lower
            .replace(" en este proyecto", "")
            .replace(" in this project", "");
        let exception = matches!(Amendment::parse(clean(text)), Some(Amendment::Skip { .. }));
        if text.len() > 3200
            || (!exception && (scope.contains("esta vez") || scope.contains("this time")))
            || text.contains([
                '"', '\'', '«', '»', '“', '”', '‘', '’', '`', '>', '<', ':', '?', '¿', '/', '\\',
                '@',
            ])
            || [
                "esta tarea",
                "por ahora",
                "solo hoy",
                "this task",
                "for now",
                "today",
                "excepto",
                "unless",
                "except ",
                "en este archivo",
                "in this file",
                "en esta rama",
                "on this branch",
                " en ",
                " in ",
                " under ",
                " solo ",
                " only ",
                " ahora ",
                " temporal",
                "provisional",
                " por el momento",
                "por esta",
                " for this ",
                " esta sesión",
                " this session",
                " quizá",
                " might ",
                " tal vez",
                " si ",
                " if ",
                " según ",
                " dice ",
                " says ",
                "ejemplo",
                "example",
                " y luego ",
            ]
            .iter()
            .any(|term| scope.contains(term))
        {
            return Self::indirect(text, &lower);
        }
        let clauses: Vec<_> = text
            .lines()
            .flat_map(|line| line.split(". "))
            .flat_map(|line| line.split(';'))
            .map(clean)
            .filter(|s| !s.is_empty())
            .collect();
        if clauses.is_empty()
            || clauses.len() > 6
            || (exception && clauses.len() != 1)
            || clauses.iter().any(|s| {
                validate(s).is_err() || (statement(s).is_none() && Amendment::parse(s).is_none())
            })
        {
            return Self::indirect(text, &lower);
        }
        let Some((client, turn)) = identity else {
            return if clauses.iter().any(|s| Amendment::parse(s).is_some()) {
                Self::Other
            } else {
                Self::Hints
            };
        };
        let Ok(hashes) = clauses
            .iter()
            .map(|s| {
                if let Some(change) = Amendment::parse(s) {
                    let form = match change {
                        Amendment::Skip { .. } => "require",
                        Amendment::Replace { .. } => "prefer",
                    };
                    return Ok((digest(repo, s)?, form, Some(change)));
                }
                let observed = statement(s).ok_or(INVALID)?;
                let form = match (observed.intent, observed.modality) {
                    (Intent::Rule, Modality::Require) => "require",
                    (Intent::Rule, Modality::Forbid) => "forbid",
                    (Intent::Pattern, Modality::Require) => "pattern",
                    (Intent::Decision, Modality::Prefer) => "prefer",
                    _ => return Err(INVALID.into()),
                };
                Ok((digest(repo, s)?, form, None))
            })
            .collect::<Result<Vec<_>>>()
        else {
            return Self::Hints;
        };
        Self::Direct {
            client,
            turn,
            hashes,
        }
    }

    pub fn needs_store(&self) -> bool {
        matches!(self, Self::Direct { .. } | Self::Blocked)
    }

    pub fn register(
        &self,
        db: &Connection,
        repo: &Repo,
        project: i64,
        epoch: i64,
        session: &str,
    ) -> Result<Option<String>> {
        // Drop fingerprints when expired but remember old IDs for a day
        // so replaying a delayed prompt cannot renew its reference.
        db.execute("DELETE FROM capture_item WHERE ticket IN (SELECT ticket FROM capture_turn WHERE expires<=unixepoch())", [])?;
        db.execute(
            "DELETE FROM capture_turn WHERE state!='blocked' AND expires<=unixepoch()-86400",
            [],
        )?;
        if let Self::Direct {
            turn,
            client,
            hashes,
        } = self
        {
            let existing = db
                .query_row(
                    "SELECT state,client,ticket FROM capture_turn WHERE epoch=? AND turn=?",
                    params![epoch, turn],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                        ))
                    },
                )
                .optional()?;
            if let Some((state, original, ticket)) = existing {
                if state != "open" {
                    return Ok(None);
                }
                let mut stmt = db.prepare("SELECT digest FROM capture_item WHERE ticket=?")?;
                let saved = stmt
                    .query_map([&ticket], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<std::collections::BTreeSet<_>>>()?;
                if original != *client || saved != hashes.iter().map(|(h, ..)| h.clone()).collect()
                {
                    db.execute(
                        "UPDATE capture_turn SET state='closed' WHERE ticket=?",
                        [ticket],
                    )?;
                    return Ok(None);
                }
                return pending(db, epoch, session);
            }
        }
        db.execute(
            "DELETE FROM capture_turn WHERE epoch=? AND state='blocked'",
            [epoch],
        )?;
        db.execute(
            "UPDATE capture_turn SET state='closed' WHERE epoch=? AND state='open'",
            [epoch],
        )?;
        match self {
            Self::Other | Self::Hints | Self::Mixed => Ok(self.advice()),
            Self::Blocked => {
                db.execute(
                    "INSERT INTO capture_turn(epoch,turn,client,state) VALUES(?,'','','blocked')",
                    [epoch],
                )?;
                Ok(None)
            }
            Self::Direct {
                client,
                turn,
                hashes,
            } => {
                let ticket: String = db.query_row(
                    "INSERT INTO capture_turn(epoch,turn,client,state) VALUES(?,?,?,'open') RETURNING ticket",
                    params![epoch,turn,client], |row| row.get(0))?;
                for (hash, form, change) in hashes {
                    db.execute(
                        "INSERT OR IGNORE INTO capture_item(ticket,digest,form) VALUES(?,?,?)",
                        params![ticket, hash, form],
                    )?;
                    if let Some(change) = change {
                        let snapshot = Snapshot::observe(db, repo, project, change)?;
                        if matches!(change, Amendment::Skip { .. }) && snapshot.issue.is_some() {
                            db.execute(
                                "UPDATE capture_turn SET state='closed' WHERE ticket=?",
                                [&ticket],
                            )?;
                            return Ok(None);
                        }
                        snapshot.bind(db, &ticket, hash)?;
                    }
                }
                pending(db, epoch, session)
            }
        }
    }
}

fn pending(db: &Connection, epoch: i64, session: &str) -> Result<Option<String>> {
    Ok(db.query_row("SELECT ticket,turn FROM capture_turn JOIN capture_item USING(ticket)
        WHERE epoch=? AND state='open' AND expires>unixepoch() AND unit IS NULL LIMIT 1",
        [epoch], |r| {
            let ticket:String=r.get(0)?;
            let turn:String=r.get(1)?;
            Ok(format!("Memphia: for each unsaved direct project rule, decision, correction or task exception in this user turn, call remember once with its exact sentence as text and these arguments: session={session} turn={turn} capture={ticket}\nSkip quotes, secrets, other temporary requests and opt-outs. Do not retry refusals as hints."))
        }).optional()?)
}

pub fn blocked(db: &Connection, project: i64, repo: &Repo, session: Option<&str>) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM capture_turn t JOIN hook_epoch e ON e.id=t.epoch
        WHERE project_id=?1 AND tree=?2 AND state='blocked' AND (session=?3 OR (?3='' AND expires>unixepoch())))",
        params![project, repo.tree.to_str().ok_or("tree")?, session],
        |row| row.get(0),
    )?)
}

/// Retrying a withheld instruction as an ordinary hint must not put it back
/// into the context through a different table.
pub fn check_hint(db: &Connection, project: i64, hash: &str) -> Result<()> {
    let withheld:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM capture_item JOIN capture_turn USING(ticket)
        JOIN hook_epoch ON epoch=hook_epoch.id WHERE project_id=? AND digest=? AND unit=0 AND expires>unixepoch())",
        params![project,hash], |r|r.get(0))?;
    if withheld {
        return Err("possible_conflict".into());
    }
    Ok(())
}

pub fn hint_digest(repo: &Repo, text: &str) -> Result<Option<String>> {
    (statement(text).is_some() || Amendment::parse(clean(text)).is_some())
        .then(|| digest(repo, text))
        .transpose()
}

pub fn reminder(
    db: &Connection,
    project: i64,
    repo: &Repo,
    session: &str,
    turn: Option<&str>,
) -> Result<Option<String>> {
    let epoch = db
        .query_row(
            "UPDATE capture_turn SET reminded=1 WHERE state='open' AND reminded=0
        AND expires>unixepoch() AND (?1 IS NULL OR turn=?1) AND epoch=(
            SELECT id FROM hook_epoch WHERE project_id=?2 AND tree=?3 AND session=?4)
        AND EXISTS(SELECT 1 FROM capture_item i WHERE i.ticket=capture_turn.ticket AND unit IS NULL)
        RETURNING epoch",
            params![turn, project, repo.tree.to_str().ok_or("tree")?, session],
            |r| r.get::<_, i64>(0),
        )
        .optional()?;
    match epoch {
        Some(epoch) => pending(db, epoch, session),
        None => Ok(None),
    }
}

pub struct Request<'a> {
    pub ticket: &'a str,
    pub turn: &'a str,
    pub session: &'a str,
    pub text: &'a str,
}

pub fn save(repo: &Repo, store: &mut Store, input: Request<'_>, json: bool) -> Result<String> {
    let raw = clean(input.text);
    let change = Amendment::parse(raw);
    let hash = digest(repo, raw)?;
    let project = store.project;
    let tx = store
        .db
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (client, previous, form): (String, Option<i64>, String) = tx
        .query_row(
            "SELECT t.client,i.unit,i.form FROM capture_turn t JOIN capture_item i USING(ticket)
         JOIN hook_epoch e ON e.id=t.epoch WHERE t.ticket=? AND i.digest=? AND e.project_id=?
         AND e.tree=? AND e.session=? AND t.turn=? AND t.state='open' AND t.expires>unixepoch()",
            params![
                input.ticket,
                hash,
                project,
                repo.tree.to_str().ok_or("tree")?,
                input.session,
                input.turn
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or(INVALID)?;
    let (id, state) = if let Some(id) = previous {
        (id, "duplicate")
    } else {
        let snapshot = match &change {
            Some(c) => Snapshot::checked(&tx, repo, project, c, input.ticket, &hash)?,
            None => Snapshot::default(),
        };
        let (id, state) = if let Some(issue) = &snapshot.issue {
            withhold(&tx, project, snapshot.prior, issue)?;
            (0, "conflict")
        } else if let Some((task, _)) = snapshot.task {
            let (id, revision) = snapshot.prior.ok_or(INVALID)?;
            tx.execute("INSERT INTO task_exception VALUES(?,?,?,?,?)
                ON CONFLICT(project_id,tree,task,knowledge_id) DO UPDATE SET revision=excluded.revision",
                params![project,repo.tree.to_str().ok_or("tree")?,task,id,revision])?;
            (id, "task_exception")
        } else {
            let body = match &change {
                Some(Amendment::Replace { current, .. }) => current.as_str(),
                None => raw,
                _ => return Err(INVALID.into()),
            };
            let candidate = statement(body).ok_or(INVALID)?;
            match existing(&tx, project, candidate, snapshot.prior)? {
                Some(id) => (id, "duplicate"),
                None => {
                    // Exact digest match against a complete, independently checked
                    // hook clause. No model-supplied scope, force or origin.
                    let (intent, modality) = match form.as_str() {
                        "require" => (Intent::Rule, Modality::Require),
                        "forbid" => (Intent::Rule, Modality::Forbid),
                        "pattern" => (Intent::Pattern, Modality::Require),
                        "prefer" => (Intent::Decision, Modality::Prefer),
                        _ => return Err(INVALID.into()),
                    };
                    let observed = Statement {
                        text: body,
                        scope: &Scope::Project,
                        duration: Duration::Lasting,
                        intent,
                        modality,
                    };
                    let reason = [" para ", " porque ", " because ", " in order to "]
                        .into_iter()
                        .find_map(|sep| {
                            candidate
                                .text
                                .split_once(sep)
                                .map(|(_, reason)| reason.trim())
                        })
                        .filter(|s| !s.is_empty());
                    let id = Store::capture_direct(
                        &tx,
                        project,
                        candidate,
                        Origin::Direct(observed),
                        Retention::Allowed,
                        (&client, input.turn),
                        (reason, snapshot.prior),
                    )?;
                    (id, "active")
                }
            }
        };
        tx.execute(
            "UPDATE capture_item SET unit=? WHERE ticket=? AND digest=?",
            params![id, input.ticket, hash],
        )?;
        memory::mark_saved(&tx, project, repo, Some(input.session))?;
        (id, state)
    };
    tx.commit()?;
    if id == 0 {
        return Err("possible_conflict: existing context kept; do not save as a hint".into());
    }
    Ok(display(
        json,
        json!({"id":id,"state":state,"cause":"direct","client":client}),
        format!("#{id} {state} · direct · {client}"),
    ))
}

fn existing(
    db: &Connection,
    project: i64,
    candidate: Statement<'_>,
    prior: Option<(i64, i64)>,
) -> Result<Option<i64>> {
    let mut query = db.prepare(
        "SELECT knowledge_id,body,intent,revision,scope FROM knowledge_revision
        JOIN knowledge ON knowledge_id=id JOIN activation USING(knowledge_id,revision)
        JOIN revision_binding USING(knowledge_id,revision)
        WHERE project_id=? AND state='active' ORDER BY knowledge_id",
    )?;
    let mut rows = query.query([project])?;
    let mut conflict = None;
    while let Some(row) = rows.next()? {
        let key = (row.get(0)?, row.get(3)?);
        if prior == Some(key) {
            continue;
        }
        let text: String = row.get(1)?;
        let intent: Option<String> = row.get(2)?;
        if clean(&text).eq_ignore_ascii_case(candidate.text)
            && prior.is_none()
            && row.get::<_, String>(4)? == "project"
        {
            db.execute("INSERT INTO reaffirmation(knowledge_id,revision) VALUES(?,?)
                ON CONFLICT(knowledge_id,revision) DO UPDATE SET count=count+1,last_seen=CURRENT_TIMESTAMP",
                params![key.0,key.1])?;
            return Ok(Some(key.0));
        }
        if possible_conflict(&text, intent.as_deref(), candidate) {
            conflict = Some(key);
        }
    }
    if conflict.is_some() {
        withhold(db, project, conflict, "possible_conflict")?;
        return Ok(Some(0));
    }
    Ok(None)
}

fn possible_conflict(text: &str, intent: Option<&str>, candidate: Statement<'_>) -> bool {
    // Preserving two named fields is additive. Only strip the shared wording
    // for complete, affirmative rules with a single identifier each. Keep
    // negations, qualifiers and free-form subjects on the conservative path.
    fn preserved_field(text: &str) -> Option<&str> {
        let mut words = clean(text).split_whitespace().rev();
        let field = words.next()?;
        if !field.starts_with(|c: char| c.is_alphabetic() || c == '_')
            || !field.chars().all(|c| c.is_alphanumeric() || c == '_')
        {
            return None;
        }
        let prefix = words.rev().collect::<Vec<_>>().join(" ").to_lowercase();
        matches!(
            prefix.as_str(),
            "siempre conserva el campo" | "always preserve the field" | "always keep the field"
        )
        .then_some(field)
    }
    if intent == Some("rule")
        && candidate.intent == Intent::Rule
        && candidate.modality == Modality::Require
        && let (Some(a), Some(b)) = (preserved_field(text), preserved_field(candidate.text))
    {
        return a.to_lowercase() == b.to_lowercase();
    }

    // Two unqualified preferences might be alternatives even in one
    // message. Explicit, unrelated purposes can coexist across turns.
    fn purpose(text: &str) -> Option<&str> {
        [" para ", " for "].into_iter().find_map(|sep| {
            text.split_once(sep)
                .map(|(_, tail)| tail.trim())
                .filter(|s| !s.is_empty())
        })
    }
    if intent == Some("decision")
        && candidate.intent == Intent::Decision
        && !matches!((purpose(text), purpose(candidate.text)), (Some(a), Some(b)) if !a.eq_ignore_ascii_case(b))
    {
        return true;
    }

    // Shared project wording alone must not prevent later unrelated rules.
    // Keep short subjects such as Go and C#.
    fn subjects(text: &str) -> impl Iterator<Item = String> + '_ {
        text.split_whitespace()
            .map(|s| s.trim_matches(['.', ',', '!']).to_lowercase())
            .filter(|s| {
                !matches!(
                    s.as_str(),
                    "" | "para"
                        | "for"
                        | "from"
                        | "como"
                        | "con"
                        | "porque"
                        | "los"
                        | "las"
                        | "que"
                        | "una"
                        | "and"
                        | "our"
                        | "never"
                        | "always"
                        | "preferimos"
                        | "siempre"
                        | "nunca"
                        | "the"
                        | "prefer"
                        | "este"
                        | "this"
                        | "project"
                        | "proyecto"
                        | "hemos"
                        | "decidido"
                        | "decided"
                        | "usar"
                        | "use"
                        | "uses"
                        | "usa"
                        | "el"
                        | "la"
                        | "de"
                        | "en"
                        | "a"
                        | "un"
                        | "in"
                        | "we"
                        | "to"
                        | "of"
                        | "componentes"
                        | "nuevos"
                        | "deben"
                        | "new"
                        | "components"
                        | "must"
                )
            })
    }
    let terms = subjects(candidate.text).collect::<std::collections::BTreeSet<_>>();
    terms.is_empty() || subjects(text).any(|s| terms.contains(&s))
}
