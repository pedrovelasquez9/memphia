use crate::{
    Result, checked, display,
    repo::Repo,
    revisions::{Change, Relation, Revision, active},
    store::Store,
};
use clap::{Args, ValueEnum};
use memphia_core::{Scope, validate};
use serde_json::json;
use std::{
    io::{self, Write},
    path::PathBuf,
};

#[derive(Clone, Copy, ValueEnum)]
enum Priority {
    Must,
    Should,
}

#[derive(Args)]
#[group(required=false,multiple=false,id="scope",args=["project","dir","file","command"])]
pub(crate) struct Location {
    #[arg(long)]
    project: bool,
    #[arg(long)]
    dir: Option<PathBuf>,
    #[arg(long)]
    file: Option<PathBuf>,
    /// Literal prefix of program and arguments, for example "pnpm test"
    #[arg(long,value_parser=checked)]
    command: Option<String>,
}
impl Location {
    pub(crate) fn missing(&self) -> bool {
        !self.project && self.dir.is_none() && self.file.is_none() && self.command.is_none()
    }
    pub(crate) fn apply(self, repo: &Repo, r: &mut Revision) -> Result<()> {
        let scope = match (self.project, self.dir, self.file) {
            (true, _, _) => Scope::Project,
            (_, Some(p), _) => Scope::Dir(repo.relative(&p)?),
            (_, _, Some(p)) => Scope::File(repo.relative(&p)?),
            _ if self.command.is_some() => {
                Scope::Command(memphia_core::simple_command(&self.command.unwrap())?.join(" "))
            }
            _ => return Ok(()),
        };
        let (kind, path) = scope.parts();
        if kind != "project" && path.is_empty() {
            return Err(say!("For the root, use --project", "Para la raíz usa --project").into());
        }
        r.bindings = vec![(kind.into(), path.into())];
        Ok(())
    }
}

#[derive(Args)]
pub struct Record {
    /// Start from the active revision and keep the fields you omit
    #[arg(long)]
    revise: Option<i64>,
    #[arg(long,value_parser=["constraint","procedure"],required_unless_present="revise")]
    kind: Option<String>,
    #[arg(long, value_enum, required_unless_present = "revise")]
    force: Option<Priority>,
    #[command(flatten)]
    location: Location,
    /// Statement for information only, never checked
    #[arg(long,value_parser=checked,conflicts_with="clear_evidence")]
    evidence: Option<String>,
    #[arg(long)]
    clear_evidence: bool,
    /// File and literal fragment, up to eight times
    #[arg(long,num_args=2,action=clap::ArgAction::Append,value_names=["PATH","TEXT"],conflicts_with="clear_evidence")]
    fragment: Vec<String>,
    /// ID of the active rule in conflict
    #[arg(long)]
    conflicts_with: Vec<i64>,
    /// ID of the active rule to retire on approval
    #[arg(long)]
    supersedes: Vec<i64>,
    /// Drop the inherited relations in this proposal
    #[arg(long)]
    clear_relations: bool,
    #[arg(long, hide = true, value_parser = checked)]
    client: Option<String>,
    #[arg(value_parser=checked,required_unless_present="revise")]
    body: Option<String>,
}
#[derive(Args)]
pub struct Bind {
    #[arg(long)]
    id: i64,
    #[command(flatten)]
    location: Location,
}

impl Record {
    pub fn invalid(&self) -> bool {
        self.revise.is_none() && self.location.missing()
    }
}
impl Bind {
    pub fn invalid(&self) -> bool {
        self.location.missing()
    }
}
pub(crate) fn prompt(question: &str) -> Result<String> {
    print!("{question} > ");
    io::stdout().flush()?;
    let mut s = String::new();
    io::stdin().read_line(&mut s)?;
    Ok(s.trim_end_matches(['\r', '\n']).to_owned())
}
fn render(r: &Revision) -> String {
    let mut lines = vec![
        text!(
            "#{} r{} · {} · author {:?} · origin {:?}",
            "#{} r{} · {} · autor {:?} · origen {:?}",
            r.id,
            r.revision,
            r.state,
            r.author,
            r.origin
        ),
        format!("{} {} · {:?}", r.kind, r.force, r.body),
    ];
    if let Some(n) = r.base {
        lines.push(text!("Based on r{n}", "Basada en r{n}"))
    }
    for (kind, path) in &r.bindings {
        lines.push(if kind == "project" {
            say!("Project scope", "Ámbito de proyecto").into()
        } else {
            text!("Scope {kind} {path:?}", "Ámbito {kind} {path:?}")
        });
    }
    lines.push(match &r.evidence {
        Some(e) => text!("Stated evidence {e:?}", "Evidencia declarada {e:?}"),
        None => say!("No stated evidence", "Sin evidencia declarada").into(),
    });
    for (path, literal) in &r.fragments {
        lines.push(text!(
            "Fragment in {path:?} · {literal:?}",
            "Fragmento en {path:?} · {literal:?}"
        ));
    }
    if let Some(j) = &r.justification {
        lines.push(text!("Reason {j:?}", "Justificación {j:?}"))
    }
    for link in &r.relations {
        let text = if link.kind == "supersedes" {
            say!("Replaces", "Sustituye a")
        } else {
            say!("Conflicts with", "Conflicto con")
        };
        lines.push(format!("{text} #{} r{}", link.target, link.target_revision));
    }
    if let (Some(who), Some(when)) = (&r.approved_by, &r.approved_at) {
        lines.push(text!(
            "Approved by {who:?} on {when} UTC",
            "Aprobada por {who:?} el {when} UTC"
        ))
    }
    if let Some(a) = &r.activation
        && a.cause == "direct"
    {
        lines.push(text!(
            "Direct instruction · {} · {} UTC · policy {}",
            "Instrucción directa · {} · {} UTC · política {}",
            a.client.as_deref().unwrap_or_default(),
            a.activated_at,
            a.policy_version
        ));
    }
    lines.join("\n")
}
fn result(id: i64, n: i64, state: &str, json: bool) -> String {
    display(
        json,
        json!({"id":id,"revision":n,"state":state}),
        format!("#{id} r{n} {state}"),
    )
}

fn next(rows: &[Revision]) -> Result<Revision> {
    let base = active(rows).ok_or(say!(
        "There is no active revision",
        "No hay revisión activa"
    ))?;
    Ok(base.successor(rows.last().unwrap().revision + 1))
}

pub fn record(repo: &Repo, db: &mut Store, args: Record, json: bool) -> Result<String> {
    let rows = args.revise.map(|id| db.history(id)).transpose()?;
    let mut r = match &rows {
        Some(rows) => next(rows)?,
        None => Revision::draft(),
    };
    args.location.apply(repo, &mut r)?;
    if let Some(client) = args.client {
        r.origin = client;
    }
    if let Some(kind) = args.kind {
        r.kind = kind;
    }
    if r.bindings.is_empty() {
        return Err(say!(
            "Missing --project, --dir or --file",
            "Falta --project, --dir o --file"
        )
        .into());
    }
    if let Some(body) = args.body {
        r.body = body;
    }
    if let Some(force) = args.force {
        r.force = match force {
            Priority::Must => "must",
            Priority::Should => "should",
        }
        .into();
    }
    if args.clear_evidence || args.evidence.is_some() {
        r.evidence = args.evidence;
    }
    if args.clear_evidence || !args.fragment.is_empty() {
        r.fragments.clear();
        if args.fragment.len() > 16 {
            return Err(say!("The limit is eight fragments", "Máximo de ocho fragmentos").into());
        }
        for pair in args.fragment.as_chunks::<2>().0 {
            let path = repo.relative(std::path::Path::new(&pair[0]))?;
            if !crate::evidence::allowed(&path) {
                return Err(say!(
                    "Evidence path not allowed",
                    "Ruta de evidencia no autorizada"
                )
                .into());
            }
            let literal = memphia_core::normalized(&pair[1]);
            validate(&literal.replace(['\n', '\t'], " "))?;
            r.fragments.push((path, literal));
        }
        r.fragments.sort();
        r.fragments.dedup();
    }
    if args.clear_relations {
        r.relations.clear();
    }
    for (kind, ids) in [
        ("conflicts_with", args.conflicts_with),
        ("supersedes", args.supersedes),
    ] {
        for target in ids {
            if target == r.id || r.relations.iter().any(|l| l.target == target) {
                return Err(say!(
                    "Repeated target or self-reference",
                    "Destino repetido o autorreferencia"
                )
                .into());
            }
            let target_revision = active(&db.history(target)?)
                .ok_or(say!(
                    "The target must be active",
                    "El destino debe estar activo"
                ))?
                .revision;
            r.relations.push(Relation {
                kind: kind.into(),
                target,
                target_revision,
            });
        }
    }
    r.relations.sort_by_key(|l| l.target);
    if let Some(rows) = rows {
        db.change(&rows, Change::Propose(&r))?;
        return Ok(result(r.id, r.revision, "proposal", json));
    }
    let approved = if json {
        false
    } else {
        println!(
            "{}",
            text!(
                "Project {} · New rule\n{}",
                "Proyecto {} · Nueva unidad\n{}",
                db.project,
                render(&r).trim_start_matches("#0 ")
            )
        );
        decision(&prompt(say!(
            "Type APPROVE to activate it or press Enter to save it as a proposal",
            "Escribe APROBAR para activar o pulsa Intro para guardar como propuesta"
        ))?) == "approve"
    };
    let id = db.create(r, approved)?;
    Ok(result(
        id,
        1,
        if approved { "active" } else { "proposal" },
        json,
    ))
}

pub fn bind(repo: &Repo, db: &mut Store, args: Bind, json: bool) -> Result<String> {
    let rows = db.history(args.id)?;
    let mut draft = next(&rows)?;
    let previous = draft.bindings.clone();
    args.location.apply(repo, &mut draft)?;
    if draft.bindings == previous {
        return Err(say!("Give a different scope", "Indica un ámbito diferente").into());
    }
    db.change(&rows, Change::Propose(&draft))?;
    Ok(result(args.id, draft.revision, "proposal", json))
}
pub fn history(db: &Store, id: i64, json: bool) -> Result<String> {
    let rows = db.history(id)?;
    let mut data = json!(rows);
    let mut lines = rows.iter().map(render).collect::<Vec<_>>();
    let mut query = db
        .db
        .prepare("SELECT revision,count,last_seen FROM reaffirmation WHERE knowledge_id=?")?;
    let mut confirmations = query.query([id])?;
    while let Some(row) = confirmations.next()? {
        let revision: i64 = row.get(0)?;
        if let Some(i) = rows.iter().position(|v| v.revision == revision) {
            let count: i64 = row.get(1)?;
            let seen: String = row.get(2)?;
            data[i]["reaffirmations"] = json!({"count":count,"last_seen":seen});
            lines[i].push_str(&text!(
                "\nReaffirmed {count} · {seen}",
                "\nReiterada {count} · {seen}"
            ));
        }
    }
    Ok(display(json, data, lines.join("\n\n")))
}

fn comparison(rows: &[Revision], proposed: &Revision) -> String {
    let mut text = String::new();
    if let Some(base) = rows.iter().find(|r| Some(r.revision) == proposed.base) {
        text.push_str(&format!("Base\n{}\n", render(base)));
    }
    if let Some(current) = active(rows)
        && Some(current.revision) != proposed.base
    {
        text.push_str(&text!("Current\n{}\n", "Vigente\n{}\n", render(current)));
    }
    text.push_str(&text!("Proposal\n{}", "Propuesta\n{}", render(proposed)));
    text
}

/// What the person typed, whatever the language of the question.
fn decision(answer: &str) -> &'static str {
    match answer {
        _ if answer == say!("APPROVE", "APROBAR") => "approve",
        _ if answer == say!("REJECT", "RECHAZAR") => "reject",
        _ if answer == say!("EDIT", "EDITAR") => "edit",
        _ => "",
    }
}

pub fn review(db: &mut Store, id: i64, revision: Option<i64>, json: bool) -> Result<String> {
    let rows = db.history(id)?;
    let r = rows
        .iter()
        .rev()
        .find(|r| revision.map_or(r.state == "proposal", |n| r.revision == n))
        .ok_or(say!("Unknown proposal", "Propuesta desconocida"))?;
    if r.state != "proposal" {
        return Err("revision_conflict".into());
    }
    let current = active(&rows);
    let stale = r.base != current.map(|v| v.revision);
    let mut changed_targets = Vec::new();
    for link in &r.relations {
        if link.kind == "supersedes"
            && let Some(v) = active(&db.history(link.target)?)
            && v.revision != link.target_revision
        {
            changed_targets.push(v.clone());
        }
    }
    let overlaps = db
        .rules(None)?
        .into_iter()
        .filter(|rule| {
            rule.id != id
                && rule.scopes.iter().any(|s| {
                    r.bindings
                        .iter()
                        .any(|(k, p)| s.parts() == (k.as_str(), p.as_str()))
                })
        })
        .map(|rule| rule.id)
        .collect::<Vec<_>>();
    if json {
        return Ok(crate::reply(
            json!({
                "proposal":r,
                "base":rows.iter().find(|v|Some(v.revision)==r.base),
                "current":current,
                "revision_conflict":stale || !changed_targets.is_empty(),
                "changed_targets":changed_targets,
                "same_scope":overlaps
            }),
            vec![],
        ));
    }
    println!(
        "{}",
        text!(
            "Project {}\n{}",
            "Proyecto {}\n{}",
            db.project,
            comparison(&rows, r)
        )
    );
    if !overlaps.is_empty() {
        println!(
            "{}",
            text!(
                "Same scope in {overlaps:?}. Check the related rules.",
                "Mismo ámbito en {overlaps:?}. Comprueba las reglas relacionadas."
            )
        )
    }
    let answer = if !changed_targets.is_empty() {
        for target in &changed_targets {
            println!(
                "{}",
                text!("Current target\n{}", "Destino actual\n{}", render(target))
            );
        }
        println!(
            "{}",
            say!(
                "revision_conflict · The replacement points to an earlier revision.",
                "revision_conflict · La sustitución apunta a una revisión anterior."
            )
        );
        prompt(say!(
            "REJECT, or Enter to leave",
            "RECHAZAR o Intro para salir"
        ))?
    } else if stale {
        println!(
            "{}",
            say!(
                "revision_conflict · The base has changed.",
                "revision_conflict · La base ha cambiado."
            )
        );
        prompt(say!(
            "REJECT, or EDIT to propose over the current one",
            "RECHAZAR o EDITAR para proponer sobre la vigente"
        ))?
    } else {
        prompt(say!(
            "APPROVE, REJECT, EDIT, or Enter to leave",
            "APROBAR, RECHAZAR, EDITAR o Intro para salir"
        ))?
    };
    let mut edited;
    let (change, n, state) = match decision(&answer) {
        _ if !changed_targets.is_empty() && decision(&answer) != "reject" => {
            return Err("revision_conflict".into());
        }
        "approve" if stale => return Err("revision_conflict".into()),
        "approve" => (Change::Approve(r.revision), r.revision, "active"),
        "reject" => (Change::Reject(r.revision), r.revision, "rejected"),
        "edit" => {
            edited = r.successor(rows.last().unwrap().revision + 1);
            if stale {
                edited.base = Some(
                    current
                        .ok_or(say!("There is no active base", "Sin base activa"))?
                        .revision,
                );
            }
            let body = prompt(say!("New full text", "Nuevo texto completo"))?;
            validate(&body)?;
            edited.body = body;
            (
                Change::Edit(r.revision, &edited),
                edited.revision,
                "proposal",
            )
        }
        _ if stale => return Err("revision_conflict".into()),
        _ => return Ok(result(id, r.revision, "proposal", false)),
    };
    if let Err(e) = db.change(&rows, change) {
        if e.to_string() == "revision_conflict"
            && let Ok(latest) = db.history(id)
        {
            println!(
                "{}",
                text!(
                    "Changes during the review\n{}",
                    "Cambios durante la revisión\n{}",
                    comparison(&latest, r)
                )
            );
            if let Some(changed) = latest.iter().find(|v| v.revision == r.revision && *v != r) {
                println!(
                    "{}",
                    text!(
                        "Current content\n{}",
                        "Contenido actual\n{}",
                        render(changed)
                    )
                );
            }
            for link in &r.relations {
                if let Ok(target) = db.history(link.target)
                    && let Some(v) = active(&target)
                    && v.revision != link.target_revision
                {
                    println!(
                        "{}",
                        text!("Current target\n{}", "Destino actual\n{}", render(v))
                    );
                }
            }
        }
        return Err(e);
    }
    Ok(result(id, n, state, false))
}

pub fn forget(db: &mut Store, id: i64, json: bool) -> Result<String> {
    if json {
        return Err(say!(
            "forget needs a person to confirm it, without --json",
            "forget requiere confirmación en modo humano"
        )
        .into());
    }
    let rows = db.history(id)?;
    let expected = text!("FORGET {id}", "OLVIDAR {id}");
    println!(
        "{}",
        render(active(&rows).unwrap_or_else(|| rows.last().unwrap()))
    );
    println!(
        "{}",
        text!(
            "Project {} · {} revisions and their dependencies will be deleted. Earlier copies are kept.",
            "Proyecto {} · Se eliminarán {} revisiones y sus dependencias. Las copias anteriores se conservan.",
            db.project,
            rows.len()
        )
    );
    if prompt(&text!(
        "Type {expected} to confirm",
        "Escribe {expected} para confirmar"
    ))? != expected
    {
        return Ok(say!("Cancelled", "Cancelado").into());
    }
    db.change(&rows, Change::Forget)?;
    Ok(text!("#{id} deleted", "#{id} eliminado"))
}
