//! Moves knowledge between installations. Imported hints stay isolated even after rule review.
use crate::{
    Result, display, evidence, files, memory, repo::Repo, revisions::Revision, store::Store,
};
use memphia_core::{normalized, simple_command, validate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

const FORMAT: u8 = 2;
const MAX_FILE: u64 = 16 * 1024 * 1024;
const MAX_BLOCKS: usize = 64;
const MAX_UNITS: usize = 200;
const MAX_PARTS: usize = 8;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    memphia_export: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    units: Vec<Unit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blocks: Vec<Vec<Unit>>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Unit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    intent: Option<String>,
    kind: String,
    force: String,
    body: String,
    scopes: Vec<(String, String)>,
    fragments: Vec<(String, String)>,
}

impl Unit {
    fn into_proposal(self, repo: &Repo) -> Result<Revision> {
        let is_memory = self.kind == "memory";
        if !(is_memory || matches!(self.kind.as_str(), "constraint" | "procedure"))
            || !(matches!(self.force.as_str(), "must" | "should")
                || (is_memory && self.force == "hint"))
            || self
                .intent
                .as_deref()
                .is_some_and(|s| is_memory || !matches!(s, "pattern" | "decision" | "rule"))
            || self.scopes.is_empty()
            || self.scopes.len() > MAX_PARTS
            || self.fragments.len() > MAX_PARTS
        {
            return Err(say!("unsupported format", "formato no admitido").into());
        }
        validate(&self.body)?;
        let mut proposal = Revision::draft();
        proposal.body = self.body;
        (proposal.kind, proposal.force, proposal.origin) = if is_memory {
            ("memory".into(), "hint".into(), "import memory".into())
        } else {
            (
                self.kind,
                self.force,
                self.intent
                    .map_or_else(|| "import".into(), |s| format!("import {s}")),
            )
        };
        proposal.bindings = self
            .scopes
            .into_iter()
            .map(|(kind, path)| local_scope(repo, kind, &path))
            .collect::<Result<_>>()?;
        proposal.bindings.sort();
        proposal.bindings.dedup();
        for (path, literal) in self.fragments {
            let literal = normalized(&literal);
            if !evidence::allowed(&path) {
                return Err(say!(
                    "evidence path not allowed",
                    "ruta de evidencia no autorizada"
                )
                .into());
            }
            validate(&literal.replace(['\n', '\t'], " "))?;
            proposal.fragments.push((path, literal));
        }
        proposal.fragments.sort();
        proposal.fragments.dedup();
        Ok(proposal)
    }
}

fn local_scope(repo: &Repo, kind: String, path: &str) -> Result<(String, String)> {
    let path = match kind.as_str() {
        "project" if path.is_empty() => String::new(),
        "dir" | "file" if evidence::allowed(path) => repo.relative(&repo.root.join(path))?,
        "command" => simple_command(path)?.join(" "),
        _ => return Err(say!("unsupported scope", "ámbito no admitido").into()),
    };
    if kind != "project" && path.is_empty() {
        return Err(say!("unsupported scope", "ámbito no admitido").into());
    }
    Ok((kind, path))
}

pub fn export(db: &Store, file: &Path, json: bool) -> Result<String> {
    let tx = db.db.unchecked_transaction()?;
    let mut units = vec![];
    for rule in db.rules(None)? {
        let history = crate::revisions::history(&tx, db.project, rule.id)?;
        let active = crate::revisions::active(&history).ok_or("revision_conflict")?;
        units.push(Unit {
            intent: active
                .activation
                .as_ref()
                .and_then(|a| a.intent.clone())
                .or_else(|| {
                    active
                        .origin
                        .strip_prefix("import ")
                        .filter(|s| matches!(*s, "decision" | "rule" | "pattern"))
                        .map(String::from)
                }),
            kind: active.kind.clone(),
            force: active.force.clone(),
            body: active.body.clone(),
            scopes: active.bindings.clone(),
            fragments: active.fragments.clone(),
        });
    }
    for entry in memory::load(&db.db, db.project)? {
        let (kind, path) = entry.memory.scope.parts();
        units.push(Unit {
            intent: None,
            kind: "memory".into(),
            force: "hint".into(),
            scopes: vec![(kind.into(), path.into())],
            body: entry.memory.body,
            fragments: entry.fragments,
        });
    }
    tx.commit()?;
    let count = units.len();
    if count > MAX_UNITS * MAX_BLOCKS
        || units
            .iter()
            .any(|u| u.scopes.len() > MAX_PARTS || u.fragments.len() > MAX_PARTS)
    {
        return Err(say!(
            "Export cancelled. The limit is 12800 items, with eight scopes and fragments each",
            "Exportación cancelada. Máximo 12800 unidades y ocho ámbitos y fragmentos por unidad"
        )
        .into());
    }
    let package = Package {
        memphia_export: FORMAT,
        units: vec![],
        blocks: units.chunks(MAX_UNITS).map(|s| s.to_vec()).collect(),
    };
    let file = std::path::absolute(file)?;
    if file.try_exists()? {
        return Err(say!(
            "The destination file already exists",
            "El archivo de destino ya existe"
        )
        .into());
    }
    let text = serde_json::to_string_pretty(&package)?;
    if text.len() as u64 > MAX_FILE {
        return Err(say!(
            "Export cancelled. The limit is 16 MiB",
            "Exportación cancelada. El máximo es 16 MiB"
        )
        .into());
    }
    files::save(&file, &text, true)?;
    Ok(display(
        json,
        json!({"exported":count,"file":file}),
        text!(
            "{count} items exported to {}",
            "{count} unidades exportadas en {}",
            file.display()
        ),
    ))
}

pub fn import(repo: &Repo, db: &mut Store, file: &Path, json: bool) -> Result<String> {
    if file.metadata()?.len() > MAX_FILE {
        return Err(say!(
            "The file is too large. The limit is 16 MiB",
            "Archivo demasiado grande. El máximo es 16 MiB"
        )
        .into());
    }
    let text = files::read(file)?.ok_or(say!("File not found", "Archivo no encontrado"))?;
    // Export writes the format key first. Never rewrite a value inside user content.
    let text = if let Some(name) = crate::repo::previous_profile()
        && let Some(fields) = text.trim_start().strip_prefix('{')
        && let Some(rest) = fields
            .trim_start()
            .strip_prefix(&format!(r#""{name}_export""#))
    {
        format!(r#"{{"memphia_export"{rest}"#)
    } else {
        text
    };
    let package: Package = serde_json::from_str(&text)
        .map_err(|_| say!("Unsupported format", "Formato no admitido"))?;
    let units = match package.memphia_export {
        1 if package.blocks.is_empty()
            && package.units.len() <= MAX_UNITS
            && text.len() <= 1024 * 1024 =>
        {
            package.units
        }
        FORMAT
            if package.units.is_empty()
                && package.blocks.len() <= MAX_BLOCKS
                && package.blocks.iter().all(|b| b.len() <= MAX_UNITS) =>
        {
            package.blocks.into_iter().flatten().collect()
        }
        _ => {
            return Err(say!(
                "Unsupported format or oversized block",
                "Formato no admitido o bloque demasiado grande"
            )
            .into());
        }
    };
    let proposals = units
        .into_iter()
        .enumerate()
        .map(|(index, unit)| {
            unit.into_proposal(repo).map_err(|error| {
                text!(
                    "Nothing was imported. Item {}: {error}",
                    "No se importó nada. Unidad {}: {error}",
                    index + 1
                )
                .into()
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let total = proposals.len();
    let (ids, hints) = db.quarantine(proposals)?;
    let known = total - ids.len() - hints;
    let mut message = text!(
        "{} proposals and {hints} isolated hints. Nothing was activated.",
        "{} propuestas y {hints} pistas aisladas. Nada se ha activado.",
        ids.len()
    );
    for id in &ids {
        message.push_str(&format!("\nmemphia review --id {id}"));
    }
    if known > 0 {
        message.push_str(&text!(
            "\nSkipped {known} already known.",
            "\nOmitidas {known} ya conocidas."
        ));
    }
    Ok(display(
        json,
        json!({"hints":hints,"proposals":ids,"already_known":known}),
        message,
    ))
}
