//! Bind the observed correction to its base before the agent calls remember.
use crate::{Result, repo::Repo, store::Store};
use memphia_core::{Rule, capture::Amendment};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Default, PartialEq)]
pub struct Snapshot {
    pub prior: Option<(i64, i64)>,
    pub task: Option<(String, i64)>,
    pub issue: Option<String>,
}

impl Snapshot {
    pub fn observe(db: &Connection, repo: &Repo, project: i64, change: &Amendment) -> Result<Self> {
        let mut snapshot = Self::default();
        let mut stmt = db.prepare(
            "SELECT knowledge_id,revision,body,intent,modality FROM knowledge_revision
            JOIN activation USING(knowledge_id,revision) JOIN knowledge ON knowledge_id=id
            JOIN revision_binding USING(knowledge_id,revision)
            WHERE project_id=? AND state='active' AND scope='project' ORDER BY knowledge_id",
        )?;
        let mut rows = stmt.query([project])?;
        while let Some(row) = rows.next()? {
            if !change.matches(&row.get::<_, String>(2)?) {
                continue;
            }
            if snapshot.prior.is_some() {
                snapshot.issue = Some("ambiguous_target".into());
                return Ok(snapshot);
            }
            snapshot.prior = Some((row.get(0)?, row.get(1)?));
            let (intent, modality) = match change {
                Amendment::Replace { .. } => ("decision", "prefer"),
                Amendment::Skip { .. } => ("rule", "require"),
            };
            if row.get::<_, Option<String>>(3)?.as_deref() != Some(intent)
                || row.get::<_, Option<String>>(4)?.as_deref() != Some(modality)
            {
                snapshot.issue = Some("insufficient_authority".into());
            }
        }
        if snapshot.prior.is_none() {
            snapshot.issue = Some("no_matching_target".into());
        }
        if snapshot.issue.is_none() && matches!(change, Amendment::Skip { .. }) {
            snapshot.task=db.query_row("SELECT task,version FROM work_state WHERE project_id=? AND tree=? AND branch_ref=?
                AND progress IS NOT NULL AND expires_at>unixepoch()",
                params![project,repo.tree.to_str().ok_or("tree")?,repo.branch_ref()?],
                |r| Ok((r.get(0)?,r.get(1)?))).optional()?;
            if snapshot.task.is_none() {
                snapshot.issue = Some("no_branch_task".into());
            }
        }
        Ok(snapshot)
    }

    pub fn bind(&self, db: &Connection, ticket: &str, digest: &str) -> Result<()> {
        db.execute("UPDATE capture_item SET target=?,base=?,issue=?,task=?,task_version=? WHERE ticket=? AND digest=?",
            params![self.prior.map(|v|v.0),self.prior.map(|v|v.1),self.issue,
                self.task.as_ref().map(|t|&t.0),self.task.as_ref().map(|t|t.1),ticket,digest])?;
        Ok(())
    }

    pub fn checked(
        db: &Connection,
        repo: &Repo,
        project: i64,
        change: &Amendment,
        ticket: &str,
        digest: &str,
    ) -> Result<Self> {
        let mut original=db.query_row("SELECT target,base,issue,task,task_version FROM capture_item WHERE ticket=? AND digest=?",
            params![ticket,digest], |r|Ok(Self{
                prior:r.get::<_,Option<i64>>(0)?.zip(r.get(1)?),
                issue:r.get(2)?,task:r.get::<_,Option<String>>(3)?.zip(r.get(4)?)
            }))?;
        if original.issue.is_none() && original != Self::observe(db, repo, project, change)? {
            original.issue = Some("stale_base".into());
        }
        Ok(original)
    }
}

pub fn withhold(
    db: &Connection,
    project: i64,
    prior: Option<(i64, i64)>,
    reason: &str,
) -> Result<()> {
    // A concurrent forget may have removed the base. Never recreate it.
    db.execute("INSERT INTO discrepancy(project_id,target,base,reason)
        SELECT ?1,a.knowledge_id,a.revision,?4 FROM (SELECT 1) LEFT JOIN activation a ON a.knowledge_id=?2 AND a.revision=?3",
        params![project,prior.map(|p|p.0),prior.map(|p|p.1),reason])?;
    Ok(())
}

/// Revisions that an exception suspends while the task of the current branch lasts.
pub fn paused(repo: &Repo, store: &Store) -> Result<Vec<(i64, i64)>> {
    let mut query=store.db.prepare("SELECT knowledge_id,revision,branch_ref FROM task_exception JOIN work_state
        USING(project_id,tree,task) WHERE project_id=? AND tree=? AND progress IS NOT NULL AND expires_at>unixepoch()")?;
    let mut rows = query.query(params![store.project, repo.tree.to_str().ok_or("tree")?])?;
    let mut branch = None;
    let mut keys = vec![];
    while let Some(row) = rows.next()? {
        if branch.is_none() {
            branch = repo.branch_ref()?;
        }
        if branch.as_ref() == Some(&row.get::<_, String>(2)?) {
            keys.push((row.get(0)?, row.get(1)?));
        }
    }
    Ok(keys)
}

pub fn applicable(repo: &Repo, store: &Store, explain: Option<i64>) -> Result<Vec<Rule>> {
    let mut rules = store.rules(explain)?;
    let paused = paused(repo, store)?;
    for rule in &mut rules {
        if paused.contains(&(rule.id, rule.revision)) {
            rule.active = false;
            rule.kind = "task_exception".into();
        }
    }
    rules.retain(|r| r.kind != "task_exception" || explain == Some(r.id));
    Ok(rules)
}

pub fn conflicts(store: &Store, json: bool) -> Result<String> {
    let mut query=store.db.prepare("SELECT target,base,reason,observed_at FROM discrepancy WHERE project_id=? ORDER BY rowid DESC LIMIT 50")?;
    let mut rows = query.query([store.project])?;
    let mut entries = Vec::new();
    let mut lines = Vec::new();
    while let Some(row) = rows.next()? {
        let id: Option<i64> = row.get(0)?;
        let base: Option<i64> = row.get(1)?;
        let reason: String = row.get(2)?;
        let date: String = row.get(3)?;
        let explanation = match reason.as_str() {
            "ambiguous_target" => {
                say!("Multiple matching decisions", "Varias decisiones coinciden")
            }
            "insufficient_authority" => say!(
                "Manual or different authority",
                "La autoridad es manual o distinta"
            ),
            "no_matching_target" => say!(
                "No matching project revision",
                "No hay una revisión de proyecto que coincida"
            ),
            "no_branch_task" => say!("No active branch task", "La rama no tiene una tarea activa"),
            "stale_base" => say!(
                "The revision or task changed",
                "Cambió la revisión o la tarea"
            ),
            _ => say!(
                "Possible conflict, current revision kept",
                "Posible conflicto, se conservó la revisión vigente"
            ),
        };
        let target = id
            .zip(base)
            .map_or_else(String::new, |(i, b)| format!(" #{i} r{b}"));
        lines.push(format!("{date}{target} · {explanation}"));
        entries.push(serde_json::json!({"id":id,"base":base,"reason":reason,"date":date,"explanation":explanation}));
    }
    if lines.is_empty() {
        lines.push(say!("No discrepancies.", "Sin discrepancias.").into());
    }
    Ok(crate::display(
        json,
        serde_json::json!(entries),
        lines.join("\n"),
    ))
}
