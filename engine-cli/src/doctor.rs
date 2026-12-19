//! Compares what is installed with what `setup` would leave. It never changes anything.
use crate::{
    Result,
    client_hooks::{Installation, executable},
    display, files,
    repo::{Repo, chosen_home, repositories},
    setup::{CLIENTS, command_available, keep_data_folder},
    store,
};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const SERVER_LIMIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq)]
enum State {
    Good,
    Note,
    Bad,
}
#[derive(Default)]
struct Report(Vec<(String, String, Option<String>)>, bool);
impl Report {
    fn add(&mut self, state: State, text: impl Into<String>, fix: Option<&str>) {
        let mark = match state {
            State::Good => "✓",
            State::Note => "·",
            State::Bad => "✗",
        };
        self.1 |= state == State::Bad;
        self.0
            .push((mark.into(), text.into(), fix.map(str::to_owned)));
    }
}

fn database(report: &mut Report) {
    match store::inspect() {
        Ok(Some((path, store::SCHEMA))) => {
            let path = files::json_path(&path).unwrap_or_default();
            report.add(
                State::Good,
                text!("Data in {path}", "Datos en {path}"),
                None,
            );
        }
        Ok(Some((_, version))) if version > store::SCHEMA => report.add(
            State::Bad,
            say!(
                "The data is from a newer version of Memphia",
                "Los datos son de una versión más reciente de Memphia"
            ),
            Some(say!(
                "Run setup from a trusted Memphia build that supports this database",
                "Ejecuta setup desde una versión de confianza de Memphia compatible con esta base"
            )),
        ),
        Ok(Some(_)) => report.add(
            State::Bad,
            say!(
                "The data is from an earlier version",
                "Los datos son de una versión anterior"
            ),
            Some("memphia setup"),
        ),
        Ok(None) => report.add(
            State::Bad,
            say!("There is no database yet", "Todavía no hay base de datos"),
            Some("memphia setup"),
        ),
        Err(error) => report.add(
            State::Bad,
            text!("Database · {error}", "Base de datos · {error}"),
            None,
        ),
    }
}

fn clients(report: &mut Report) {
    let installation = Installation::current();
    let mut found = false;
    for client in CLIENTS.iter().filter(|client| (client.found)()) {
        found = true;
        let outcome = match &installation {
            Ok(installation) => (client.check)(installation),
            Err(error) => Err(error.to_string().into()),
        };
        match outcome {
            Ok(()) => {
                let reminder = installation.as_ref().map_or("", client.reminder);
                let state = if reminder.is_empty() {
                    State::Good
                } else {
                    State::Note
                };
                report.add(state, format!("{}{reminder}", client.name), None);
            }
            Err(error) => report.add(
                State::Bad,
                format!("{} · {error}", client.name),
                Some("memphia setup"),
            ),
        }
    }
    if !found {
        report.add(
            State::Bad,
            say!(
                "Neither Claude Code nor Codex was found",
                "No se encuentra Claude Code ni Codex"
            ),
            Some(say!(
                "install one of them and run memphia setup",
                "instala uno de los dos y ejecuta memphia setup"
            )),
        );
    }
}

fn outside() -> String {
    let names = repositories(Path::new("."));
    if names.is_empty() {
        return say!(
            "This folder is not a Git repository. Agents opened here have no memory",
            "Esta carpeta no es un repositorio Git. Los agentes que abras aquí no tienen memoria"
        )
        .into();
    }
    text!(
        "This folder contains several repositories, each with its own memory: {}\n  Agents receive each one when they work on its files",
        "Esta carpeta contiene varios repositorios, cada uno con su memoria: {}\n  Los agentes reciben la de cada uno al trabajar en sus archivos",
        names.join(", ")
    )
}

struct Project {
    state: State,
    text: String,
    /// A query is only safe when it neither fails by design nor moves saved data.
    can_query: bool,
}
fn project() -> Project {
    let idle = |state, text: &str| Project {
        state,
        text: text.into(),
        can_query: false,
    };
    let repo = match Repo::find(Path::new(".")) {
        Ok(Some(repo)) => repo,
        Ok(None) => return idle(State::Note, &outside()),
        Err(_) => {
            return idle(
                State::Bad,
                say!("Git cannot be run", "No se puede ejecutar Git"),
            );
        }
    };
    if repo.holds_data() {
        return idle(
            State::Note,
            say!(
                "Memphia does nothing in this repository because it contains its data folder",
                "Memphia no actúa en este repositorio porque contiene su carpeta de datos"
            ),
        );
    }
    if !repo.enabled() {
        return idle(
            State::Note,
            say!(
                "Memphia is off in this repository. Turn it on with memphia on",
                "Memphia está desactivado en este repositorio. Actívalo con memphia on"
            ),
        );
    }
    match store::look(&repo) {
        Ok((rules, count, true)) => idle(
            State::Good,
            &text!(
                "This repository moved to another folder. Its memory comes back on first use · rules: {rules} · memories: {count}",
                "Este repositorio ha cambiado de carpeta. Su memoria vuelve en el primer uso · reglas: {rules} · recuerdos: {count}"
            ),
        ),
        Ok((rules, count, false)) => Project {
            state: State::Good,
            text: match (rules, count) {
                (0, 0) => say!(
                    "Repository active, no memories yet",
                    "Repositorio activo, sin recuerdos todavía"
                )
                .into(),
                _ => text!(
                    "Repository active · rules: {rules} · memories: {count}",
                    "Repositorio activo · reglas: {rules} · recuerdos: {count}"
                ),
            },
            can_query: true,
        },
        Err(error) => idle(State::Bad, &error.to_string()),
    }
}

/// Starts the installed server like a client does and reads one answer.
fn server_answers(can_query: bool) -> Result<bool> {
    let mut command = Command::new(executable()?);
    if let Some(home) = chosen_home() {
        command.env("MEMPHIA_HOME", home);
    }
    let mut child = command
        .arg("mcp")
        .env_remove("CLAUDE_PROJECT_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("No input")?;
    let query = if can_query {
        (1, "tools/call", json!({"name":"recall","arguments":{}}))
    } else {
        (1, "tools/list", json!({}))
    };
    for (id, method, parameters) in [
        (0, "initialize", json!({"protocolVersion":"2025-06-18"})),
        query,
    ] {
        let message = json!({"jsonrpc":"2.0","id":id,"method":method,"params":parameters});
        writeln!(input, "{message}")?;
    }
    drop(input);
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed() > SERVER_LIMIT {
            child.kill()?;
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output()?;
    let answers: Vec<Value> = String::from_utf8(output.stdout)?
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    Ok(answers.len() == 2
        && answers[0]["result"]["serverInfo"]["name"] == "memphia"
        && (!can_query || answers[1]["result"]["isError"] == false))
}

/// Returns the text to show and whether everything is right.
pub fn run(json: bool) -> Result<(String, bool)> {
    let mut report = Report::default();
    let program = executable()?;
    if program.is_file() {
        let text = format!(
            "Memphia {} · {}",
            env!("CARGO_PKG_VERSION"),
            files::json_path(&program)?
        );
        report.add(State::Good, text, None);
        if !command_available() {
            report.add(
                State::Note,
                say!(
                    "This terminal does not find the memphia command",
                    "Esta terminal no encuentra el comando memphia"
                ),
                Some(say!("open a new terminal", "abre una terminal nueva")),
            );
        }
    } else {
        report.add(
            State::Bad,
            say!(
                "Memphia is not installed on this computer",
                "Memphia no está instalado en este equipo"
            ),
            Some("memphia setup"),
        );
    }
    match keep_data_folder() {
        Ok(None) => (),
        Ok(Some(home)) => report.add(
            State::Note,
            text!(
                "The clients save in {home}, but this terminal would use another folder",
                "Los clientes guardan en {home}, pero esta terminal usaría otra carpeta"
            ),
            Some(&text!(
                "set MEMPHIA_HOME={home} to use the other commands here",
                "define MEMPHIA_HOME={home} para usar aquí los demás comandos"
            )),
        ),
        Err(error) => report.add(State::Bad, error.to_string(), None),
    }
    database(&mut report);
    clients(&mut report);
    let Project {
        state,
        text,
        can_query,
    } = project();
    report.add(state, text, None);
    if program.is_file() {
        if server_answers(can_query).unwrap_or(false) {
            report.add(
                State::Good,
                say!("The server answers", "El servidor responde"),
                None,
            );
        } else {
            report.add(
                State::Bad,
                say!("The server does not answer", "El servidor no responde"),
                Some(say!(
                    "fix the points above or run memphia setup",
                    "corrige los puntos anteriores o ejecuta memphia setup"
                )),
            );
        }
    }
    report.add(
        State::Note,
        say!(
            "This checks the installation, not what the model does. To see it work, tell an agent “Always preserve the field selDelta68” in a test repository and run memphia rules",
            "Esto comprueba la instalación, no lo que hace el modelo. Para verlo en marcha, di a un agente «Siempre conserva el campo selDelta68» en un repositorio de prueba y ejecuta memphia rules"
        ),
        None,
    );
    let lines: Vec<_> = report
        .0
        .iter()
        .map(|(mark, text, fix)| match fix {
            Some(fix) => format!("{mark} {text}\n  → {fix}"),
            None => format!("{mark} {text}"),
        })
        .collect();
    let items: Vec<_> = report
        .0
        .iter()
        .map(|(mark, text, fix)| json!({"ok":mark != "✗","text":text,"fix":fix}))
        .collect();
    let failed = report.1;
    let result = json!({"healthy":!failed,"items":items});
    Ok((display(json, result, lines.join("\n")), !failed))
}

/// What `memphia` shows without arguments.
pub fn overview() -> String {
    let installed = Installation::current().is_ok_and(|installation| {
        CLIENTS
            .iter()
            .any(|client| (client.found)() && (client.check)(&installation).is_ok())
    });
    let next = if installed {
        say!(
            "Open Claude Code or Codex in a repository and work as usual. To check the installation: memphia doctor",
            "Abre Claude Code o Codex en un repositorio y trabaja con normalidad. Para comprobar la instalación: memphia doctor"
        )
    } else {
        say!("Next step: memphia setup", "Siguiente paso: memphia setup")
    };
    text!(
        "Memphia {} · Local memory for coding agents\n{}\n{next}\nAll commands: memphia --help",
        "Memphia {} · Memoria local para agentes de desarrollo\n{}\n{next}\nTodos los comandos: memphia --help",
        env!("CARGO_PKG_VERSION"),
        project().text
    )
}
