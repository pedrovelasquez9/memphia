//! One process per worktree, decided by the real folder it was started in.
use crate::{
    Result, display, files,
    repo::{Repo, database},
    store::{Access, Store},
    tasks,
};
use memphia_core::continuity::Cadence;
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::{num::NonZeroU16, path::PathBuf, time::Duration};

#[derive(clap::Subcommand)]
pub enum Action {
    /// Print a local mcpServers block to import in Orca
    Config {
        /// Successful MCP calls between checks
        #[arg(long, default_value = "5")]
        every: NonZeroU16,
    },
    /// Show local figures of this worktree without printing memories
    Status,
    #[command(hide = true)]
    Serve(Binding),
}

#[derive(clap::Args)]
pub struct Binding {
    #[arg(long)]
    project: i64,
    #[arg(long)]
    home: PathBuf,
    #[arg(long)]
    common: PathBuf,
    #[arg(long)]
    every: NonZeroU16,
}

impl Binding {
    pub fn check(&self, repo: &Repo, db: &Store) -> Result<()> {
        if db.project != self.project
            || !self.common.is_absolute()
            || !self.home.is_absolute()
            || repo.common != self.common.canonicalize()?
            || database(Some(repo), false)?.parent() != Some(self.home.canonicalize()?.as_path())
        {
            return Err(say!(
                "The Orca project or database does not match the local settings",
                "El proyecto o la base de Orca no coincide con la configuración local"
            )
            .into());
        }
        Ok(())
    }
}

pub fn configure(repo: &Repo, db: &Store, action: Action, json_mode: bool) -> Result<String> {
    let data = match action {
        Action::Config { every } => {
            let database = database(Some(repo), false)?;
            let home = files::json_path(
                database
                    .parent()
                    .ok_or(say!("The database has no folder", "Base sin directorio"))?,
            )?;
            let args = vec![
                "orca".to_owned(),
                "serve".into(),
                "--project".into(),
                db.project.to_string(),
                "--home".into(),
                home.clone(),
                "--common".into(),
                files::json_path(&repo.common)?,
                "--every".into(),
                every.to_string(),
            ];
            json!({"mcpServers":{"memphia":{"command":files::json_path(&std::env::current_exe()?)?,"args":args,"env":{"MEMPHIA_HOME":home}}}})
        }
        Action::Status => status(repo, db)?,
        Action::Serve(_) => {
            return Err(say!(
                "This mode is only for the server",
                "Modo reservado al servidor"
            )
            .into());
        }
    };
    let text = serde_json::to_string_pretty(&data)?;
    Ok(display(json_mode, data, text))
}

// Auxiliary data, apart from the main database and its schema.
// It keeps only totals per worktree and the last technical check.
fn metrics(repo: &Repo, create: bool) -> Result<Option<Connection>> {
    let path = database(Some(repo), false)?.with_file_name("orca-pilot.db");
    if !create && !path.try_exists()? {
        return Ok(None);
    }
    let flags = if create {
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let conn = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    conn.busy_timeout(Duration::from_millis(300))?;
    conn.execute_batch("PRAGMA trusted_schema=OFF;")?;
    if create {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS pilot_v1(
            project INTEGER NOT NULL, tree TEXT NOT NULL, sessions INTEGER DEFAULT 0,
            calls INTEGER DEFAULT 0, saves INTEGER DEFAULT 0, resumes INTEGER DEFAULT 0,
            checks INTEGER DEFAULT 0, bytes INTEGER DEFAULT 0,
            snapshot TEXT, checked_at INTEGER,
            PRIMARY KEY(project,tree))",
        )?;
    }
    Ok(Some(conn))
}

fn status(repo: &Repo, db: &Store) -> Result<Value> {
    use rusqlite::OptionalExtension;
    let mut report = json!({"version":env!("CARGO_PKG_VERSION"),"project":db.project,"pilot":null});
    if let Some(conn) = metrics(repo, false)? {
        let row = conn
            .query_row(
                "SELECT sessions,calls,saves,resumes,checks,bytes,checked_at,snapshot
             FROM pilot_v1 WHERE project=? AND tree=?",
                params![db.project, repo.tree.to_str().ok_or("worktree")?],
                |r| {
                    let n = |i: usize| r.get::<_, i64>(i);
                    let counters = json!({
                        "sessions":n(0)?,"calls":n(1)?,"checkpoints":n(2)?,"resumes":n(3)?,
                        "periodic_checks":n(4)?,"output_bytes":n(5)?,
                        "estimated_output_tokens":(n(5)?+2)/3,
                        "checked_at":r.get::<_,Option<i64>>(6)?
                    });
                    Ok((counters, r.get::<_, Option<String>>(7)?))
                },
            )
            .optional()?;
        if let Some((mut counters, snapshot)) = row {
            if let Some(text) = snapshot {
                let latest: tasks::PilotSnapshot = serde_json::from_str(&text)?;
                counters["snapshot"] = json!(latest);
            }
            report["pilot"] = counters;
        }
    }
    Ok(report)
}

pub struct Pilot<'a> {
    pub binding: &'a Binding,
    cadence: Cadence,
    repo: Repo,
    stats: Option<Connection>,
    first: bool,
    reminder_pending: bool,
}

impl<'a> Pilot<'a> {
    pub fn start(binding: &'a Binding) -> Result<Self> {
        let repo = Repo::detect()?;
        let db = Store::open(&repo, Access::Read)?;
        binding.check(&repo, &db)?;
        let stats = metrics(&repo, true).unwrap_or_else(|_| {
            eprintln!(
                "{}",
                say!(
                    "memphia: local metrics are not available",
                    "memphia: métricas locales no disponibles"
                )
            );
            None
        });
        Ok(Self {
            binding,
            cadence: Cadence::new(binding.every),
            repo,
            stats,
            first: true,
            reminder_pending: false,
        })
    }

    fn snapshot(&self) -> Result<tasks::PilotSnapshot> {
        let db = Store::open(&self.repo, Access::Read)?;
        self.binding.check(&self.repo, &db)?;
        tasks::pilot_snapshot(&self.repo, &db)
    }

    pub fn observe(&mut self, tool: Option<&str>, result: &mut Value) -> Result<()> {
        let saved = tool == Some("checkpoint");
        let due = tool.is_some() && self.cadence.due(saved);
        let sample = if due || saved || tool.is_none() {
            self.snapshot().ok()
        } else {
            None
        };
        if tool.is_none() {
            if let Some(ref state) = sample {
                let intro = result["instructions"].as_str().unwrap_or_default();
                result["instructions"] = json!(format!(
                    "{intro} Pending tasks in this worktree: {}. With changes: {}. Not fully checked: {}.",
                    state.pending, state.changed, state.unchecked
                ));
            }
        } else if self.first {
            self.first = false;
            if !matches!(tool, Some("recall" | "resume" | "checkpoint")) {
                self.recover(result)?;
            }
        }
        self.reminder_pending = !saved && (self.reminder_pending || due);
        if self.reminder_pending && tool.is_some() {
            let reminder = "Memphia · If work is in progress, save a checkpoint now with the progress and pending work before changing accounts.";
            self.reminder_pending = !append(result, reminder);
        }
        let Some(stats) = &self.stats else {
            return Ok(());
        };
        let bytes = if tool.is_some() {
            i64::try_from(result.to_string().len())?
        } else {
            0
        };
        let snapshot = sample.as_ref().map(serde_json::to_string).transpose()?;
        stats.execute(
            "INSERT INTO pilot_v1(project,tree,sessions,calls,saves,resumes,checks,bytes,snapshot,checked_at)
             VALUES(?,?,?,?,?,?,?,?,?,CASE WHEN ?9 IS NOT NULL THEN unixepoch() END)
             ON CONFLICT(project,tree) DO UPDATE SET sessions=sessions+excluded.sessions,calls=calls+excluded.calls,
             saves=saves+excluded.saves,resumes=resumes+excluded.resumes,checks=checks+excluded.checks,
             bytes=bytes+excluded.bytes,snapshot=coalesce(excluded.snapshot,snapshot),
             checked_at=coalesce(excluded.checked_at,checked_at)",
            params![self.binding.project,self.repo.tree.to_str().ok_or("worktree")?,
                tool.is_none(),tool.is_some(),saved,tool==Some("resume"),due,bytes,snapshot],
        )?;
        Ok(())
    }

    // Task data only travels as tool content and within the budget.
    fn recover(&self, result: &mut Value) -> Result<()> {
        let db = Store::open(&self.repo, Access::Read)?;
        self.binding.check(&self.repo, &db)?;
        let summary = tasks::session_summary(
            &self.repo,
            &db,
            std::time::Instant::now() + Duration::from_secs(2),
        )?;
        if summary.is_empty() {
            return Ok(());
        }
        append(result, &summary);
        Ok(())
    }
}

fn append(result: &mut Value, text: &str) -> bool {
    let data = json!({"type":"text","text":text});
    if memphia_core::Budget::default().fits(result.to_string().len() + data.to_string().len() + 1)
        && let Some(items) = result["content"].as_array_mut()
    {
        items.push(data);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn extra_context_must_fit() {
        let mut output = serde_json::json!({"content":[{"type":"text","text":"x".repeat(1700)}]});
        assert!(!super::append(&mut output, &"y".repeat(100)));
        assert_eq!(output["content"].as_array().unwrap().len(), 1);
    }
}
