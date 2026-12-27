#![forbid(unsafe_code)]
#[macro_use]
mod language;
mod amendment;
mod capture;
mod claude;
mod claude_setup;
mod client_hooks;
mod codex_setup;
mod context;
mod control;
mod doctor;
mod evidence;
mod exchange;
mod files;
mod json_edit;
mod mcp;
mod memory;
mod orca;
mod repo;
mod review;
mod revisions;
mod search;
mod setup;
mod sha256;
mod store;
mod tasks;
mod workflow;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use memphia_core::{Decision, Target, Validity, validate};
use repo::Repo;
use serde::Serialize;
use serde_json::{Value, json};
use std::{path::PathBuf, process::ExitCode};
use store::{Access, Choice, Store};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const POLICY_VERSION: u8 = 2;

#[derive(Parser)]
#[command(name = "memphia", version)]
struct Cli {
    /// Print JSON for scripts
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Option<Action>,
}
/// The everyday commands are hidden from the automatic list because this text opens with them.
const ENGLISH_HELP: &str = "Memphia · Local project memory for coding agents

Usage: memphia [COMMAND]

Every day:
  setup     Connect Memphia to Claude Code and Codex on this computer, or disconnect it
  doctor    Check the installation and say how to fix it
  memories  List or delete the memories of this repository
  search    Search the memories and rules of this repository
  off       Turn Memphia off in this repository and keep its memory
  on        Turn it on again

Advanced:
{subcommands}

Options:
{options}";
const SPANISH_HELP: &str = "Memphia · Memoria local de proyectos para agentes de desarrollo

Uso: memphia [COMANDO]

Cada día:
  setup     Conecta Memphia con Claude Code y Codex en este equipo, o lo desconecta
  doctor    Comprueba la instalación y dice cómo arreglarla
  memories  Lista o borra los recuerdos de este repositorio
  search    Busca en los recuerdos y las reglas de este repositorio
  off       Desactiva Memphia en este repositorio y conserva su memoria
  on        Vuelve a activarlo

Avanzado:
{subcommands}

Opciones:
{options}";
fn parse(line: impl IntoIterator<Item = std::ffi::OsString>) -> clap::error::Result<Cli> {
    let help = if language::spanish() {
        SPANISH_HELP
    } else {
        ENGLISH_HELP
    };
    let command = language::translate_help(Cli::command()).help_template(help);
    Cli::from_arg_matches(&command.try_get_matches_from(line)?)
}
#[derive(Subcommand)]
enum Action {
    /// Inspect project memory
    Status,
    /// List active rules
    Rules,
    /// List current tasks
    Tasks,
    /// List proposals and imported hints to review
    Pending,
    /// Undo a revision
    Undo {
        #[arg(long)]
        id: i64,
        #[arg(long)]
        expected_version: i64,
    },
    /// Back up all projects
    Backup { file: PathBuf },
    /// Restore into a new profile
    Restore { file: PathBuf },
    /// Install Memphia on this computer and connect it to Claude Code and Codex
    #[command(hide = true)]
    Setup(setup::Setup),
    /// Check the installation and say how to fix it
    #[command(hide = true)]
    Doctor,
    /// Prepare the current Git project. Rarely needed, because saving already does it
    Init {
        /// Recover the memory of this project if the folder moved
        #[arg(long, conflicts_with = "new", value_parser = clap::value_parser!(i64).range(1..))]
        project: Option<i64>,
        /// Start without memory in a folder that was moved or copied
        #[arg(long)]
        new: bool,
    },
    /// Turn Memphia off in this repository and keep its memory
    #[command(hide = true)]
    Off,
    /// Turn Memphia on again in this repository
    #[command(hide = true)]
    On,
    /// Save or finish the temporary progress of a task
    Checkpoint(tasks::Checkpoint),
    /// Read the task and check the commit and the files
    Resume(tasks::BranchTask),
    /// Copy a task to another worktree of the same project
    Transfer(tasks::Transfer),
    /// Propose a rule from a task entry or a memory
    Promote(tasks::Promote),
    /// Save a hint or a direct instruction verified by the prompt hook
    Remember(memory::Remember),
    /// Gather context at startup, before writing a path or before a simple command
    Recall {
        #[arg(long, conflicts_with = "shell")]
        path: Option<PathBuf>,
        /// Shell text limited to plain words
        #[arg(long)]
        shell: Option<String>,
    },
    /// Search words in the active rules and memories of the project
    #[command(hide = true)]
    Search {
        /// Rebuild the index from the saved data
        #[arg(long, conflicts_with = "text")]
        rebuild: bool,
        #[arg(value_parser = checked, required_unless_present = "rebuild")]
        text: Option<String>,
    },
    /// Save the active rules and memories in a new file
    Export { file: PathBuf },
    /// Import proposals and isolated hints without activating them
    Import { file: PathBuf },
    /// Serve an MCP client over standard input and output
    Mcp,
    /// MCP settings and diagnostics for several accounts in Orca
    Orca {
        #[command(subcommand)]
        action: orca::Action,
    },
    /// List or delete the memories of the project
    #[command(hide = true)]
    Memories(memory::Memories),
    /// Ask for approval. With --json it only saves a proposal
    Record(workflow::Record),
    /// Propose another scope for the active revision
    Bind(workflow::Bind),
    /// Show a proposal to approve, edit or reject
    Review {
        #[arg(long)]
        id: i64,
        #[arg(long)]
        revision: Option<i64>,
    },
    /// Explain withheld instructions without revealing their text
    Conflicts,
    /// List the revisions in order of creation
    History {
        #[arg(long)]
        id: i64,
    },
    /// Delete a rule and its dependencies after confirming
    Forget {
        #[arg(long)]
        id: i64,
    },
    /// Check whether the active rules still match this worktree
    Check,
    /// Look up a path or the arguments of a command
    Resolve(Query),
    /// Explain why a rule is included or left out
    Explain {
        #[command(flatten)]
        query: Query,
        /// Include the last automatic delivery for this session
        #[arg(long)]
        session: Option<String>,
        #[arg(long,value_parser=clap::value_parser!(i64).range(1..))]
        id: i64,
    },
}
#[derive(clap::Args)]
#[group(skip)]
struct Query {
    #[arg(long,required_unless_present_any=["command","shell"],conflicts_with_all=["command","shell"])]
    path: Option<PathBuf>,
    /// Arguments after --, for example --command -- pnpm test
    #[arg(long, requires = "args", conflicts_with = "shell")]
    command: bool,
    /// Shell text limited to plain words
    #[arg(long)]
    shell: Option<String>,
    #[arg(last = true, requires = "command")]
    args: Vec<String>,
}
fn checked(s: &str) -> std::result::Result<String, String> {
    validate(s).map_err(str::to_string)?;
    Ok(s.into())
}

#[derive(Serialize)]
struct Reply<T> {
    schema_version: u8,
    policy_version: u8,
    result: T,
    warnings: Vec<&'static str>,
}
fn reply(result: impl Serialize, warnings: Vec<&'static str>) -> String {
    serde_json::to_string(&Reply {
        schema_version: 2,
        policy_version: POLICY_VERSION,
        result,
        warnings,
    })
    .expect("serializable reply")
}
fn package(d: &Decision, json_mode: bool) -> String {
    let mut warnings = vec![];
    if d.missing_must > 0 {
        warnings.push(say!(
            "Some must rules are missing. See memphia explain.",
            "Faltan reglas must. Consulta memphia explain."
        ))
    } else if d.omitted > 0 {
        warnings.push(say!(
            "Some recommendations were left out. See memphia explain.",
            "Se omitieron recomendaciones. Consulta memphia explain."
        ))
    }
    if d.items
        .iter()
        .any(|r| matches!(r.validity, Validity::NeedsReview(_)))
    {
        warnings.push(say!(
            "Some must rules have doubtful evidence. See memphia check.",
            "Hay reglas must con evidencia dudosa. Consulta memphia check."
        ));
    }
    if d.withheld > 0 {
        warnings.push(say!(
            "Recommendations left out because of doubtful evidence. See memphia check.",
            "Recomendaciones omitidas por evidencia dudosa. Consulta memphia check."
        ));
    }
    if json_mode {
        #[derive(Serialize)]
        struct Item<'a> {
            id: i64,
            revision: i64,
            force: &'static str,
            kind: &'a str,
            body: &'a str,
            validity: &'static str,
            #[serde(skip_serializing_if = "Option::is_none")]
            issue: Option<&'static str>,
        }
        #[derive(Serialize)]
        struct Package<'a> {
            items: Vec<Item<'a>>,
            omitted: usize,
            withheld: usize,
            missing_must: usize,
            incomplete: bool,
        }
        let items = d
            .items
            .iter()
            .map(|r| Item {
                id: r.id,
                revision: r.revision,
                force: r.force.name(),
                kind: &r.kind,
                body: &r.body,
                validity: r.validity.name(),
                issue: r.validity.issue(),
            })
            .collect();
        reply(
            Package {
                items,
                omitted: d.omitted,
                withheld: d.withheld,
                missing_must: d.missing_must,
                incomplete: d.omitted > 0,
            },
            warnings,
        )
    } else {
        let mut lines: Vec<_> = d
            .items
            .iter()
            .map(|r| {
                format!(
                    "#{} r{} [{} · {} · {}{}] {}",
                    r.id,
                    r.revision,
                    r.kind,
                    r.force.name(),
                    r.validity.name(),
                    r.validity
                        .issue()
                        .map(|s| format!(" · {s}"))
                        .unwrap_or_default(),
                    r.body
                )
            })
            .collect();
        if d.omitted > 0 {
            lines.push(text!(
                "{} Omitted {} (must {}).",
                "{} Omitidas {} (must {}).",
                warnings[0],
                d.omitted,
                d.missing_must
            ));
        }
        lines.extend(
            warnings
                .iter()
                .skip(usize::from(d.omitted > 0))
                .map(|s| s.to_string()),
        );
        if lines.is_empty() {
            lines.push(say!("No matches.", "Sin coincidencias.").into())
        }
        lines.join("\n")
    }
}
fn display(json_mode: bool, data: Value, human: String) -> String {
    if json_mode {
        reply(data, vec![])
    } else {
        human
    }
}
fn execute(line: Vec<String>, scope: Option<&orca::Binding>) -> Result<String> {
    let cli = parse(line.into_iter().map(Into::into))?;
    let command = cli
        .command
        .ok_or(say!("The command is missing", "Falta el comando"))?;
    if !Repo::detect()?.enabled() {
        return Err(disabled().into());
    }
    run(command, cli.json, scope)
}
fn disabled() -> &'static str {
    say!(
        "Memphia is off in this repository. Turn it on with memphia on",
        "Memphia está desactivado en este repositorio. Actívalo con memphia on"
    )
}

impl Action {
    fn saves(&self) -> bool {
        self.access() == Access::Save
            || matches!(
                self,
                Action::Undo { .. }
                    | Action::Promote(_)
                    | Action::Transfer(_)
                    | Action::Bind(_)
                    | Action::Review { .. }
            )
    }
    fn access(&self) -> Access {
        match self {
            Action::Init { new: true, .. } => Access::Init(Choice::New),
            Action::Init { project, .. } => {
                Access::Init(project.map_or(Choice::Unset, Choice::Existing))
            }
            Action::Checkpoint(_)
            | Action::Remember(_)
            | Action::Import { .. }
            | Action::Record(_)
            | Action::Orca {
                action: orca::Action::Config { .. },
            } => Access::Save,
            _ => Access::Read,
        }
    }
}
fn run(command: Action, json: bool, scope: Option<&orca::Binding>) -> Result<String> {
    let repo = Repo::detect()?;
    if matches!(command, Action::Off | Action::On) {
        let enabled = matches!(command, Action::On);
        repo.enable(enabled)?;
        // A later opt-in must not revive an outstanding turn.
        if !enabled
            && let Ok(db) = Store::open(&repo, Access::Read)
            && db.project != 0
        {
            db.db.execute(
                "DELETE FROM capture_turn WHERE epoch IN
                (SELECT id FROM hook_epoch WHERE project_id=?)",
                [db.project],
            )?;
        }
        let message = if enabled {
            say!(
                "Memphia is on in this repository. Open a new session.",
                "Memphia activo en este repositorio. Abre una sesión nueva."
            )
        } else {
            say!(
                "Memphia is off in this repository. Its memory is kept.",
                "Memphia desactivado en este repositorio. Su memoria se conserva."
            )
        };
        return Ok(display(json, json!({"enabled":enabled}), message.into()));
    }
    match &command {
        Action::Backup { file } => return store::snapshot(&repo, file, false, json),
        Action::Restore { file } => return store::snapshot(&repo, file, true, json),
        _ => {}
    }
    let access = command.access();
    if command.saves() && !repo.enabled() {
        return Err(disabled().into());
    }
    let mut db = Store::open(&repo, access)?;
    let notice = db.notice;
    let text = answer(command, json, scope, &repo, &mut db)?;
    Ok(match notice {
        Some(notice) if json => {
            eprintln!("{notice}");
            text
        }
        Some(notice) => format!("{notice}\n{text}"),
        None => text,
    })
}
fn answer(
    command: Action,
    json: bool,
    scope: Option<&orca::Binding>,
    repo: &Repo,
    db: &mut Store,
) -> Result<String> {
    if let Some(binding) = scope {
        binding.check(repo, db)?;
    }
    let project = db.project;
    match command {
        Action::Init { .. } => Ok(display(
            json,
            json!({"project_id":project,"worktree":repo.tree}),
            text!(
                "Project {project} is ready.",
                "Proyecto {project} inicializado."
            ),
        )),
        Action::Checkpoint(args) => tasks::checkpoint(repo, db, args, json),
        Action::Resume(args) => tasks::resume(repo, db, args, json),
        Action::Transfer(args) => tasks::transfer(repo, db, args, json),
        Action::Promote(args) => tasks::promote(repo, db, args, json),
        Action::Remember(args) => memory::remember(repo, db, args, json),
        Action::Recall { path, shell } => {
            let text = context::recall(repo, db, path.as_deref(), shell.as_deref())?;
            Ok(display(json, json!({"context":text}), text))
        }
        Action::Search { text, .. } => match text {
            Some(text) => search::search(repo, db, &text, json),
            None => search::rebuild(db, json),
        },
        Action::Export { file } => exchange::export(db, &file, json),
        Action::Import { file } => exchange::import(repo, db, &file, json),
        Action::Orca { action } => orca::configure(repo, db, action, json),
        Action::Status => control::status(repo, db, json),
        Action::Tasks => control::tasks(repo, db, json),
        Action::Rules => control::rules(repo, db, json),
        Action::Pending => control::pending(db, json),
        Action::Undo {
            id,
            expected_version,
        } => {
            let revision = db.undo(id, expected_version)?;
            Ok(display(
                json,
                json!({"id":id,"revision":revision}),
                format!("#{id} r{revision}"),
            ))
        }
        Action::Backup { .. }
        | Action::Restore { .. }
        | Action::Setup(_)
        | Action::Doctor
        | Action::Mcp
        | Action::Off
        | Action::On => Err(say!("This call is not supported", "No admite esta llamada").into()),
        Action::Memories(args) => memory::memories(repo, db, args, json),
        Action::Record(args) => workflow::record(repo, db, args, json),
        Action::Bind(args) => workflow::bind(repo, db, args, json),
        Action::Review { id, revision } => workflow::review(db, id, revision, json),
        Action::Conflicts => amendment::conflicts(db, json),
        Action::History { id } => workflow::history(db, id, json),
        Action::Forget { id } => workflow::forget(db, id, json),
        Action::Check => check(repo, db, json),
        Action::Resolve(q) => query(repo, db, q, None, None, json),
        Action::Explain {
            query: q,
            id,
            session,
        } => query(repo, db, q, Some(id), session.as_deref(), json),
    }
}

fn check(repo: &Repo, db: &Store, json: bool) -> Result<String> {
    let (mut rules, failures) = evidence::observe(repo, db, None, None)?;
    rules.sort_by_key(|r| r.id);
    let mut lines = vec![];
    let mut items = vec![];
    for r in rules {
        let errors = failures.get(&r.id).map(Vec::as_slice).unwrap_or_default();
        lines.push(format!("#{} r{} · {}", r.id, r.revision, r.validity.name()));
        for (path, issue) in errors {
            lines.push(format!("  {path:?} · {issue}"));
        }
        items.push(
            json!({"id":r.id,"revision":r.revision,"validity":r.validity.name(),"failures":errors}),
        );
    }
    if lines.is_empty() {
        lines.push(say!("No active rules.", "Sin reglas activas.").into())
    }
    Ok(display(json, json!({"items":items}), lines.join("\n")))
}

fn query(
    repo: &Repo,
    db: &Store,
    q: Query,
    id: Option<i64>,
    session: Option<&str>,
    json: bool,
) -> Result<String> {
    let path;
    let args;
    let target = if let Some(input) = q.path {
        path = repo.relative(&input)?;
        Target::Path(&path, repo.case_insensitive())
    } else {
        args = if let Some(text) = q.shell {
            memphia_core::simple_command(&text)?
        } else {
            q.args
        };
        if args.first().is_none_or(|a| a.is_empty())
            || args
                .iter()
                .any(|a| matches!(a.as_str(), "&&" | "||" | "|" | ";" | "&" | ">" | "<"))
        {
            return Err("unsupported_command".into());
        }
        Target::Command(&args)
    };
    let (rules, failures) = evidence::observe(repo, db, Some(target), id)?;
    let decision = context::decide(&rules, target, "")?;
    if let Some(id) = id {
        let reason = decision.reasons.get(&id).ok_or(say!(
            "Unknown ID in this project",
            "ID desconocido en este proyecto"
        ))?;
        let omitted: Vec<_> = decision
            .reasons
            .iter()
            .filter(|(_, r)| **r == "over_budget")
            .map(|(id, _)| id)
            .collect();
        let rule = rules
            .iter()
            .find(|r| r.id == id)
            .ok_or(say!("Unknown ID", "ID desconocido"))?;
        let reason = if rule.kind == "task_exception" {
            "task_exception"
        } else {
            reason
        };
        let revision = rule.revision;
        let validity = rule.applicable(target).then(|| rule.validity.name());
        let errors = failures.get(&id).map(Vec::as_slice).unwrap_or_default();
        let mut message = format!("#{id} r{revision} {reason}");
        if let Some(v) = validity {
            message.push_str(&format!(" · {v}"));
        }
        for (path, issue) in errors {
            message.push_str(&format!("\n{path:?} · {issue}"));
        }
        if !omitted.is_empty() {
            message.push_str(&text!("\nOmitted {omitted:?}", "\nOmitidas {omitted:?}"))
        }
        let mut data = json!({"id":id,"revision":revision,"reason":reason,"omitted_ids":omitted,"validity":validity,"failures":errors});
        if let Some(r) = db.history(id)?.iter().find(|r| r.revision == revision) {
            data["activation"] = json!(r.activation);
            data["origin"] = json!(r.origin);
            data["justification"] = json!(r.justification);
            message.push_str(&format!(
                " · {:?} · {:?}",
                r.origin,
                r.justification.as_deref().unwrap_or_default()
            ));
        }
        if let Some(session) = session {
            let delivery = claude::delivery(repo, db, session, rule)?;
            data["delivery"] = json!(delivery);
            message.push_str(&format!(" · {delivery}"));
        }
        Ok(display(json, data, message))
    } else {
        Ok(package(&decision, json))
    }
}

/// Names what is wrong without repeating any value, because a value may be a secret.
fn explain_usage(error: &clap::Error) -> String {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    let text = |kind| match error.get(kind) {
        Some(ContextValue::String(text)) => Some(text.clone()),
        Some(ContextValue::Strings(texts)) => Some(texts.join(" ")),
        _ => None,
    };
    let hint = |name: Option<String>| {
        name.map(|name| text!(" Did you mean {name}?", " ¿Querías decir {name}?"))
            .unwrap_or_default()
    };
    let reason = match error.kind() {
        ErrorKind::InvalidSubcommand => text!(
            "That command does not exist.{}",
            "Ese comando no existe.{}",
            hint(text(ContextKind::SuggestedSubcommand))
        ),
        ErrorKind::UnknownArgument => text!(
            "There is an option that does not exist.{}",
            "Hay una opción que no existe.{}",
            hint(text(ContextKind::SuggestedArg))
        ),
        ErrorKind::MissingRequiredArgument => text!(
            "Missing {}.",
            "Falta {}.",
            text(ContextKind::InvalidArg)
                .unwrap_or_else(|| say!("an argument", "un argumento").into())
        ),
        _ => say!(
            "Invalid arguments. Texts have 1 to 400 characters and cannot contain secrets.",
            "Argumentos inválidos. Los textos tienen de 1 a 400 caracteres y no admiten secretos."
        )
        .into(),
    };
    text!(
        "{reason} See memphia --help or add --help to the command.",
        "{reason} Consulta memphia --help o añade --help al comando."
    )
}

fn main() -> ExitCode {
    if let Err(error) = repo::load_previous_profile() {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "claude-hook")
    {
        let mut options = std::env::args_os().skip(2);
        if options.next().is_some_and(|option| option == "--home")
            && let Some(home) = options.next()
        {
            repo::use_home(home.into());
        }
        language::use_english();
        claude::hook();
        return ExitCode::SUCCESS;
    }
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    let is = |position: usize, word: &str| words.get(position).is_some_and(|given| given == word);
    if is(0, "mcp")
        || (is(0, "orca") && is(1, "serve"))
        || words.iter().any(|word| word == "--json")
    {
        language::use_english();
    }
    let cli = match parse(std::env::args_os()) {
        Ok(cli) => cli,
        Err(e) if !e.use_stderr() => {
            let _ = e.print();
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            if std::env::args_os().any(|a| a == "--json") {
                println!(
                    "{}",
                    reply(
                        Value::Null,
                        vec![say!("invalid arguments", "argumentos inválidos")]
                    )
                );
            }
            eprintln!("{}", explain_usage(&error));
            return ExitCode::from(2);
        }
    };
    let json = cli.json;
    let Some(command) = cli.command else {
        println!("{}", doctor::overview());
        return ExitCode::SUCCESS;
    };
    if matches!(&command,Action::Record(args) if args.invalid())
        || matches!(&command,Action::Bind(args) if args.invalid())
        || matches!(&command,Action::Promote(args) if args.invalid())
    {
        eprintln!(
            "{}",
            say!(
                "Use --project, --dir, --file or --command.",
                "Indica --project, --dir, --file o --command."
            )
        );
        if json {
            println!(
                "{}",
                reply(
                    Value::Null,
                    vec![say!("invalid arguments", "argumentos inválidos")]
                )
            );
        }
        return ExitCode::from(2);
    }
    let checked = match &command {
        Action::Setup(arguments) => Some(setup::run(arguments, json)),
        Action::Doctor => Some(doctor::run(json)),
        _ => None,
    };
    if let Some(Ok((text, complete))) = checked {
        println!("{text}");
        return if complete {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let server = match &command {
        Action::Mcp => Some(mcp::serve(None)),
        Action::Orca {
            action: orca::Action::Serve(binding),
        } => Some(mcp::serve(Some(binding))),
        _ => None,
    };
    if let Some(result) = server {
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("memphia: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let outcome = match checked {
        Some(Err(error)) => Err(error),
        _ => run(command, json, None),
    };
    match outcome {
        Ok(s) => {
            println!("{s}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", language::core_message(&e.to_string()));
            if json {
                let code = match e.to_string().as_str() {
                    "task_conflict" => "task_conflict",
                    "task_expired" => "task_expired",
                    "detached_head_use_task" => "detached_head_use_task",
                    "task_not_found" => "task_not_found",
                    "memory_full" => "memory_full",
                    "memory_not_found" => "memory_not_found",
                    "memory_too_long" => "memory_too_long",
                    "invalid_checkpoint" => "invalid_checkpoint",
                    "invalid_worktree" => "invalid_worktree",
                    "unsupported_command" => "unsupported_command",
                    "budget_too_small" => "budget_too_small",
                    "revision_conflict" => "revision_conflict",
                    "declared_conflict" => "declared_conflict",
                    "replacement_cycle" => "replacement_cycle",
                    _ => "operation failed",
                };
                println!("{}", reply(Value::Null, vec![code]))
            }
            ExitCode::FAILURE
        }
    }
}

#[test]
fn help_shows_every_command() {
    use clap::CommandFactory;
    for help in [ENGLISH_HELP, SPANISH_HELP] {
        let shown = Cli::command().help_template(help).render_long_help();
        let shown = shown.to_string();
        for command in Cli::command().get_subcommands() {
            let name = command.get_name();
            assert!(shown.contains(&format!("\n  {name} ")), "{name}");
        }
    }
}

#[test]
fn same_json_after_permutation() {
    use memphia_core::{Budget, Force, Rule, Scope, resolve};
    let mut rules: Vec<_> = (1..=25)
        .map(|id| Rule {
            direct_client: None,
            kind: "constraint".into(),
            id,
            revision: 1,
            body: "á🦀".repeat(20),
            force: Force::Must,
            active: true,
            validity: Default::default(),
            scopes: vec![Scope::Project],
        })
        .collect();
    let encode = |rules: &[Rule]| {
        let d = resolve(rules, "test", Budget::default(), |d| {
            package(d, true).len() + 1
        })
        .unwrap();
        assert!(d.missing_must > 0);
        let text = package(&d, true);
        assert!(text.len() < 1800);
        text
    };
    let first = encode(&rules);
    rules.reverse();
    assert_eq!(first, encode(&rules));
}
