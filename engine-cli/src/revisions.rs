use crate::{Result, store::Store};
use memphia_core::{
    Scope,
    capture::{Intent, Modality, Origin, Outcome, Retention, Statement, classify},
    replacement_cycle, simple_command, validate,
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Relation {
    pub kind: String,
    pub target: i64,
    pub target_revision: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Activation {
    pub cause: String,
    pub activated_at: String,
    pub policy_version: i64,
    pub client: Option<String>,
    pub turn_ref: Option<String>,
    pub intent: Option<String>,
    pub modality: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Revision {
    pub id: i64,
    pub revision: i64,
    pub base: Option<i64>,
    pub state: String,
    pub kind: String,
    pub body: String,
    pub force: String,
    pub bindings: Vec<(String, String)>,
    pub evidence: Option<String>,
    pub fragments: Vec<(String, String)>,
    pub relations: Vec<Relation>,
    pub justification: Option<String>,
    pub author: String,
    pub origin: String,
    pub approved_by: Option<String>,
    pub approved_at: Option<String>,
    pub activation: Option<Activation>,
}
pub fn actor() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "local".into())
}
impl Revision {
    pub fn draft() -> Self {
        Self {
            id: 0,
            revision: 1,
            base: None,
            state: "proposal".into(),
            kind: "constraint".into(),
            body: String::new(),
            force: String::new(),
            bindings: vec![],
            evidence: None,
            fragments: vec![],
            relations: vec![],
            justification: None,
            author: actor(),
            origin: "cli".into(),
            approved_by: None,
            approved_at: None,
            activation: None,
        }
    }
    pub fn successor(&self, next: i64) -> Self {
        let mut r = self.clone();
        if self.state == "active" {
            r.base = Some(self.revision);
        }
        r.revision = next;
        r.state = "proposal".into();
        r.author = actor();
        r.origin = "cli".into();
        r.approved_by = None;
        r.approved_at = None;
        r.activation = None;
        r
    }
}
pub fn active(rows: &[Revision]) -> Option<&Revision> {
    rows.iter().find(|r| r.state == "active")
}

pub(crate) fn history(db: &Connection, project: i64, id: i64) -> Result<Vec<Revision>> {
    let mut stmt = db.prepare(
        "SELECT r.revision,r.base,r.state,r.kind,r.body,r.force,e.declaration,r.justification,
 r.author,r.origin,a.actor,a.approved_at,
 x.cause,x.activated_at,x.policy_version,x.client,x.turn_ref,x.intent,x.modality
 FROM knowledge_revision r JOIN knowledge k ON r.knowledge_id=k.id
 LEFT JOIN evidence e ON e.knowledge_id=k.id AND e.revision=r.revision
 LEFT JOIN approval a ON a.knowledge_id=k.id AND a.revision=r.revision
 LEFT JOIN activation x ON x.knowledge_id=k.id AND x.revision=r.revision
 WHERE k.project_id=? AND k.id=? ORDER BY r.revision",
    )?;
    let mut bindings = db.prepare(
        "SELECT scope,path FROM revision_binding
         WHERE knowledge_id=? AND revision=? ORDER BY scope,path",
    )?;
    let mut links = db.prepare(
        "SELECT kind,target,target_revision FROM relation
         WHERE knowledge_id=? AND revision=? ORDER BY target",
    )?;
    let mut fragments=db.prepare(
    "SELECT path,literal FROM evidence_fragment WHERE knowledge_id=? AND revision=? ORDER BY path,literal")?;
    let mut rows = stmt.query([project, id])?;
    let mut result = vec![];
    while let Some(row) = rows.next()? {
        let revision = row.get(0)?;
        let bindings = bindings
            .query_map([id, revision], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let relations = links
            .query_map([id, revision], |r| {
                Ok(Relation {
                    kind: r.get(0)?,
                    target: r.get(1)?,
                    target_revision: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        result.push(Revision {
            id,
            revision,
            base: row.get(1)?,
            state: row.get(2)?,
            kind: row.get(3)?,
            body: row.get(4)?,
            force: row.get(5)?,
            bindings,
            evidence: row.get(6)?,
            fragments: fragments
                .query_map([id, revision], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?,
            relations,
            justification: row.get(7)?,
            author: row.get(8)?,
            origin: row.get(9)?,
            approved_by: row.get(10)?,
            approved_at: row.get(11)?,
            activation: match row.get(12)? {
                None => None,
                Some(cause) => Some(Activation {
                    cause,
                    activated_at: row.get(13)?,
                    policy_version: row.get(14)?,
                    client: row.get(15)?,
                    turn_ref: row.get(16)?,
                    intent: row.get(17)?,
                    modality: row.get(18)?,
                }),
            },
        });
    }
    if result.is_empty() {
        return Err(say!(
            "Unknown ID in this project",
            "ID desconocido en este proyecto"
        )
        .into());
    }
    Ok(result)
}

fn check_links(db: &Connection, project: i64, r: &Revision, activating: bool) -> Result<()> {
    if r.relations.is_empty() {
        return Ok(());
    }
    // A proposal cannot close a cycle with other pending proposals either.
    let mut edges = db
        .prepare(
            "SELECT l.knowledge_id,l.target FROM relation l
         JOIN knowledge_revision r USING(knowledge_id,revision)
         LEFT JOIN activation a USING(knowledge_id,revision)
         WHERE l.project_id=? AND l.kind='supersedes'
           AND (a.cause IS NOT NULL OR r.state='proposal')",
        )?
        .query_map([project], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for link in &r.relations {
        if link.target == r.id {
            return Err(say!("Self-reference", "Autorreferencia").into());
        }
        let target = history(db, project, link.target)?;
        let current = active(&target).map(|t| t.revision);
        let is_active = current == Some(link.target_revision);
        if !target
            .iter()
            .any(|t| t.revision == link.target_revision && t.activation.is_some())
        {
            return Err(say!(
                "The target was never active",
                "El destino nunca estuvo activo"
            )
            .into());
        }
        if link.kind == "conflicts_with" {
            if activating && is_active {
                return Err("declared_conflict".into());
            }
        } else {
            edges.push((r.id, link.target));
            if !is_active
                && !db
                    .prepare(
                        "SELECT 1 FROM relation JOIN activation USING(knowledge_id,revision)
 WHERE knowledge_id=? AND target=? AND target_revision=? AND kind='supersedes'",
                    )?
                    .exists([r.id, link.target, link.target_revision])?
            {
                return Err("revision_conflict".into());
            }
        }
    }
    if replacement_cycle(r.id, &edges) {
        return Err("replacement_cycle".into());
    }
    Ok(())
}

enum Source<'a> {
    Manual,
    Direct {
        client: &'a str,
        turn_ref: &'a str,
        intent: &'static str,
        modality: &'static str,
    },
}

fn activate(db: &Connection, project: i64, r: &Revision, source: Source<'_>) -> Result<()> {
    check_links(db, project, r, true)?;
    match source {
        Source::Manual => db.execute(
            "INSERT INTO approval(knowledge_id,revision,actor) VALUES(?,?,?)",
            params![r.id, r.revision, actor()],
        )?,
        Source::Direct { client, turn_ref, intent, modality } => db.execute(
            "INSERT INTO activation(knowledge_id,revision,cause,policy_version,client,turn_ref,intent,modality)
             VALUES(?,?,'direct',?,?,?,?,?)",
            params![r.id, r.revision, crate::POLICY_VERSION, client, turn_ref, intent, modality],
        )?,
    };
    let retire = |id, revision| {
        db.execute(
            "UPDATE knowledge_revision SET state='superseded'
         WHERE knowledge_id=? AND revision=? AND state='active'",
            [id, revision],
        )
    };
    if let Some(base) = r.base
        && retire(r.id, base)? != 1
    {
        return Err("revision_conflict".into());
    }
    for link in &r.relations {
        if link.kind == "supersedes" {
            retire(link.target, link.target_revision)?;
        }
    }
    let count = db.execute(
        "UPDATE knowledge_revision SET state='active'
         WHERE knowledge_id=? AND revision=? AND state='proposal'",
        [r.id, r.revision],
    )?;
    if count != 1 {
        return Err("revision_conflict".into());
    }
    Ok(())
}

pub enum Change<'a> {
    Approve(i64),
    Reject(i64),
    Edit(i64, &'a Revision),
    Propose(&'a Revision),
    Forget,
}

impl Store {
    pub fn undo(&mut self, id: i64, expected: i64) -> Result<i64> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let rows = history(&tx, self.project, id)?;
        let current = active(&rows)
            .filter(|r| r.revision == expected)
            .ok_or("revision_conflict")?;
        let prior = rows
            .iter()
            .find(|r| Some(r.revision) == current.base && r.activation.is_some())
            .ok_or("no_previous_revision")?;
        let mut draft = prior.successor(rows.last().ok_or("revision_conflict")?.revision + 1);
        draft.base = Some(expected);
        draft.origin = format!("undo:{}", prior.revision);
        insert(&tx, self.project, &draft, false)?;
        activate(&tx, self.project, &draft, Source::Manual)?;
        tx.commit()?;
        Ok(draft.revision)
    }
    pub fn history(&self, id: i64) -> Result<Vec<Revision>> {
        let tx = self.db.unchecked_transaction()?;
        history(&tx, self.project, id)
    }
    pub fn create(&mut self, draft: Revision, approve: bool) -> Result<i64> {
        self.create_checked(draft, approve, |_| Ok(()))
    }
    pub(crate) fn create_checked(
        &mut self,
        draft: Revision,
        approve: bool,
        check: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<i64> {
        self.store_new(draft, approve.then_some(Source::Manual), check)
    }

    /// Internal only. The adapter must supply the independently observed turn.
    /// Build a fresh revision so no pending proposal, links or claims from a
    /// previous memory can travel with the instruction.
    pub(crate) fn capture_direct(
        tx: &rusqlite::Transaction<'_>,
        project: i64,
        candidate: Statement<'_>,
        observed: Origin<'_>,
        retention: Retention,
        (client, turn_ref): (&str, &str),
        (reason, prior): (Option<&str>, Option<(i64, i64)>),
    ) -> Result<i64> {
        let Outcome::Revision(force) = classify(candidate, observed, retention) else {
            return Err("unsupported_activation".into());
        };
        let intent = match candidate.intent {
            Intent::Rule => "rule",
            Intent::Pattern => "pattern",
            Intent::Decision => "decision",
            _ => return Err("unsupported_activation".into()),
        };
        let modality = match candidate.modality {
            Modality::Require => "require",
            Modality::Forbid => "forbid",
            Modality::Prefer => "prefer",
            Modality::Describe => return Err("unsupported_activation".into()),
        };
        for value in [candidate.text, client, turn_ref].into_iter().chain(reason) {
            validate(value)?;
        }
        let (scope, path) = candidate.scope.parts();
        match candidate.scope {
            Scope::Project => (),
            Scope::Command(_) => {
                if simple_command(path)?.join(" ") != path {
                    return Err("unsupported_command".into());
                }
            }
            Scope::Dir(_) | Scope::File(_) if !crate::evidence::allowed(path) => {
                return Err("invalid_scope".into());
            }
            _ => (),
        }
        let mut draft = Revision::draft();
        draft.origin = "direct".into();
        draft.body = candidate.text.into();
        draft.force = force.name().into();
        draft.bindings.push((scope.into(), path.into()));
        draft.justification = reason.map(str::to_owned);
        let source = Source::Direct {
            client,
            turn_ref,
            intent,
            modality,
        };
        if let Some((id, base)) = prior {
            let rows = history(tx, project, id)?;
            let previous = active(&rows).ok_or("revision_conflict")?;
            if previous.revision != base
                || previous.force != draft.force
                || previous.bindings != draft.bindings
                || previous
                    .activation
                    .as_ref()
                    .is_none_or(|a| a.cause != "direct" || a.intent.as_deref() != Some(intent))
            {
                return Err("revision_conflict".into());
            }
            draft.id = id;
            draft.base = Some(base);
            draft.revision = rows.last().ok_or("revision_conflict")?.revision + 1;
            insert(tx, project, &draft, true)?;
            activate(tx, project, &draft, source)?;
            Ok(id)
        } else {
            Self::insert_new(tx, project, draft, Some(source))
        }
    }

    fn store_new(
        &mut self,
        draft: Revision,
        source: Option<Source<'_>>,
        check: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<i64> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check(&tx)?;
        let id = Self::insert_new(&tx, self.project, draft, source)?;
        tx.commit()?;
        Ok(id)
    }

    fn insert_new(
        tx: &rusqlite::Transaction<'_>,
        project: i64,
        mut draft: Revision,
        source: Option<Source<'_>>,
    ) -> Result<i64> {
        tx.execute("INSERT INTO knowledge(project_id) VALUES(?)", [project])?;
        draft.id = tx.last_insert_rowid();
        insert(
            tx,
            project,
            &draft,
            matches!(source, Some(Source::Direct { .. })),
        )?;
        if let Some(source) = source {
            if history(tx, project, draft.id)? != [draft.clone()] {
                return Err("revision_conflict".into());
            }
            activate(tx, project, &draft, source)?;
        }
        Ok(draft.id)
    }

    /// Saves all the proposals or none, leaving out those the project already knew in any state.
    pub fn quarantine(&mut self, proposals: Vec<Revision>) -> Result<(Vec<i64>, usize)> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut ids = vec![];
        let mut hints = 0;
        for mut proposal in proposals {
            if proposal.kind == "memory" {
                let payload=serde_json::json!({"body":proposal.body,"scopes":proposal.bindings,"fragments":proposal.fragments}).to_string();
                hints += tx.execute(
                    "INSERT OR IGNORE INTO import_hint(project_id,payload) VALUES(?,?)",
                    params![self.project, payload],
                )?;
                continue;
            }
            let same_text: Vec<i64> = tx
                .prepare(
                    "SELECT DISTINCT knowledge_id FROM knowledge_revision
 JOIN knowledge ON knowledge_id=id WHERE project_id=? AND body=?",
                )?
                .query_map(params![self.project, proposal.body], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut known = false;
            for id in same_text {
                known |= history(&tx, self.project, id)?.iter().any(|r| {
                    r.fragments == proposal.fragments
                        && (&r.body, &r.kind, &r.force, &r.bindings)
                            == (
                                &proposal.body,
                                &proposal.kind,
                                &proposal.force,
                                &proposal.bindings,
                            )
                });
            }
            if known {
                continue;
            }
            tx.execute(
                "INSERT INTO knowledge(project_id) VALUES(?)",
                [self.project],
            )?;
            proposal.id = tx.last_insert_rowid();
            insert(&tx, self.project, &proposal, false)?;
            ids.push(proposal.id);
        }
        tx.commit()?;
        Ok((ids, hints))
    }

    pub fn change(&mut self, shown: &[Revision], change: Change) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = shown
            .first()
            .ok_or(say!("Empty history", "Historial vacío"))?
            .id;
        let rows = history(&tx, self.project, id)?;
        let current = active(&rows);
        let verify = |revision: i64| -> Result<&Revision> {
            let r = rows
                .iter()
                .find(|r| r.revision == revision)
                .ok_or("revision_conflict")?;
            if r.state != "proposal" || !shown.contains(r) {
                return Err("revision_conflict".into());
            }
            Ok(r)
        };
        let propose = |draft: &Revision| -> Result<()> {
            if draft.id != id
                || draft.revision != rows.last().unwrap().revision + 1
                || draft.base != current.map(|r| r.revision)
            {
                return Err("revision_conflict".into());
            }
            insert(&tx, self.project, draft, false)
        };
        match change {
            Change::Approve(n) => {
                let r = verify(n)?;
                if r.base != current.map(|v| v.revision) || current != active(shown) {
                    return Err("revision_conflict".into());
                }
                activate(&tx, self.project, r, Source::Manual)?;
            }
            Change::Reject(n) => {
                verify(n)?;
                tx.execute(
 "UPDATE knowledge_revision SET state='rejected' WHERE knowledge_id=? AND revision=?",
 [id,n])?;
            }
            Change::Edit(n, draft) => {
                verify(n)?;
                propose(draft)?;
                tx.execute(
 "UPDATE knowledge_revision SET state='superseded' WHERE knowledge_id=? AND revision=?",
 [id,n])?;
            }
            Change::Propose(draft) => propose(draft)?,
            Change::Forget => {
                if shown != rows {
                    return Err("revision_conflict".into());
                }
                tx.execute(
                    "DELETE FROM knowledge WHERE id=? AND project_id=?",
                    [id, self.project],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

fn insert(db: &Connection, project: i64, r: &Revision, direct: bool) -> Result<()> {
    check_links(db, project, r, false)?;
    db.execute(
        "INSERT INTO knowledge_revision(knowledge_id,revision,base,kind,force,body,justification,origin,author,direct_capture)
         VALUES(?,?,?,?,?,?,?,?,?,?)",
        params![r.id,r.revision,r.base,r.kind,r.force,r.body,r.justification,r.origin,r.author,direct],
    )?;
    for (scope, path) in &r.bindings {
        db.execute(
            "INSERT INTO revision_binding VALUES(?,?,?,?)",
            params![r.id, r.revision, scope, path],
        )?;
    }
    if let Some(e) = &r.evidence {
        db.execute(
            "INSERT INTO evidence VALUES(?,?,?)",
            params![r.id, r.revision, e],
        )?;
    }
    for (path, literal) in &r.fragments {
        db.execute(
            "INSERT INTO evidence_fragment VALUES(?,?,?,?)",
            params![r.id, r.revision, path, literal],
        )?;
    }
    for link in &r.relations {
        db.execute(
            "INSERT INTO relation VALUES(?,?,?,?,?,?)",
            params![
                project,
                r.id,
                r.revision,
                link.kind,
                link.target,
                link.target_revision
            ],
        )?;
    }
    Ok(())
}
