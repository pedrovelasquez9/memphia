//! Read-only inspection of one project. Never feed pending data into resolution.
use crate::{Result, display, evidence, repo::Repo, revisions::active, store::Store};
use rusqlite::params;
use serde_json::{Value, json};

fn list(rows: Vec<Value>, json_mode: bool) -> String {
    let human = if rows.is_empty() {
        say!("No matches.", "Sin coincidencias.").to_owned()
    } else {
        rows.iter()
            .map(|r| {
                r.as_object()
                    .unwrap()
                    .iter()
                    .filter(|(_, v)| !v.is_null())
                    .map(|(key, value)| format!("{key}={value}"))
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    display(json_mode, json!(rows), human)
}

pub fn status(repo: &Repo, db: &Store, json_mode: bool) -> Result<String> {
    let mut totals = json!({"project":db.project,"enabled":repo.enabled(),"branch":repo.branch_ref()?,"schema":crate::store::SCHEMA});
    for (name, table) in [
        (
            "rules",
            "knowledge JOIN knowledge_revision ON knowledge.id=knowledge_id WHERE state='active' AND",
        ),
        (
            "pending",
            "knowledge JOIN knowledge_revision ON knowledge.id=knowledge_id WHERE state='proposal' AND",
        ),
        ("quarantined_hints", "import_hint WHERE"),
        ("hints", "memory WHERE"),
        ("conflicts", "discrepancy WHERE"),
    ] {
        totals[name] = json!(db.db.query_row(
            &format!("SELECT count(*) FROM {table} project_id=?"),
            [db.project],
            |r| r.get::<_, i64>(0)
        )?);
    }
    totals["tasks"]=json!(db.db.query_row("SELECT count(*) FROM work_state WHERE project_id=? AND tree=? AND progress IS NOT NULL AND expires_at>unixepoch()",params![db.project,repo.tree.to_str().ok_or("tree")?],|r|r.get::<_,i64>(0))?);
    totals["coverage"] = json!({"prompt":"paths_and_simple_commands","before_action":"recall","post_edit":"after_write","client_check":"memphia doctor"});
    Ok(display(
        json_mode,
        totals.clone(),
        serde_json::to_string_pretty(&totals)?,
    ))
}

pub fn rules(repo: &Repo, db: &Store, json_mode: bool) -> Result<String> {
    let (rules, _) = evidence::observe(repo, db, None, None)?;
    let mut rows = vec![];
    for rule in rules {
        let history = db.history(rule.id)?;
        let r = active(&history)
            .filter(|r| r.revision == rule.revision)
            .ok_or("revision_conflict")?;
        rows.push(json!({"id":r.id,"revision":r.revision,"kind":r.kind,"force":r.force,"body":r.body,"scopes":r.bindings,
        "validity":rule.validity.name(),"issue":rule.validity.issue(),"origin":r.origin,"activation":r.activation,"reason":r.justification}));
    }
    rows.sort_by_key(|r| r["id"].as_i64());
    Ok(list(rows, json_mode))
}

pub fn tasks(repo: &Repo, db: &Store, json_mode: bool) -> Result<String> {
    let mut query=db.db.prepare("SELECT task,version,branch_ref,progress,expires_at,branch_ref=?3 FROM work_state
        WHERE project_id=?1 AND tree=?2 AND progress IS NOT NULL AND expires_at>unixepoch() ORDER BY 6 DESC,task")?;
    let mut cursor = query.query(params![
        db.project,
        repo.tree.to_str().ok_or("tree")?,
        repo.branch_ref()?
    ])?;
    let mut rows = vec![];
    while let Some(row) = cursor.next()? {
        let notes: Value = serde_json::from_str(&row.get::<_, String>(3)?)?;
        rows.push(json!({"task":row.get::<_,String>(0)?,"version":row.get::<_,i64>(1)?,"branch":row.get::<_,Option<String>>(2)?,
            "objective":notes["objective"],"expires_at":row.get::<_,i64>(4)?,"current_branch":row.get::<_,Option<bool>>(5)?.unwrap_or(false)}));
    }
    Ok(list(rows, json_mode))
}

pub fn pending(db: &Store, json_mode: bool) -> Result<String> {
    let mut query=db.db.prepare("SELECT knowledge_id,revision,kind,body,origin,base FROM knowledge_revision JOIN knowledge ON knowledge_id=id
        WHERE project_id=? AND state='proposal' ORDER BY knowledge_id,revision")?;
    let mut rows=query.query_map([db.project],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"revision":r.get::<_,i64>(1)?,"kind":r.get::<_,String>(2)?,
        "body":r.get::<_,String>(3)?,"origin":r.get::<_,String>(4)?,"base":r.get::<_,Option<i64>>(5)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut hints = db
        .db
        .prepare("SELECT id,payload FROM import_hint WHERE project_id=? ORDER BY id")?;
    let mut cursor = hints.query([db.project])?;
    while let Some(row) = cursor.next()? {
        let hint: Value = serde_json::from_str(&row.get::<_, String>(1)?)?;
        rows.push(json!({"hint":row.get::<_,i64>(0)?,"kind":"memory","origin":"import","body":hint["body"],"scopes":hint["scopes"],"fragments":hint["fragments"]}));
    }
    Ok(list(rows, json_mode))
}
