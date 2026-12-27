//! User-level connection with Claude Code. The client registers the server with its own command.
use crate::{
    Result,
    client_hooks::{Hook, Installation, SharedFile, TOOLS, find_program, is_memphia},
    json_edit::Document,
    repo::user_folder,
};
use serde_json::{Value, json};
use std::{
    env,
    path::PathBuf,
    process::{Command, Output},
};

const HOOKS: [Hook; 4] = [
    ("SessionStart", None),
    ("UserPromptSubmit", None),
    (
        "PostToolUse",
        Some("Read|Write|Edit|AskUserQuestion|ExitPlanMode|mcp__memphia__remember"),
    ),
    ("Stop", None),
];
const PERMISSIONS: [&str; 2] = ["permissions", "allow"];

fn folder() -> Result<PathBuf> {
    match env::var_os("CLAUDE_CONFIG_DIR") {
        Some(folder) => Ok(folder.into()),
        None => Ok(user_folder()?.join(".claude")),
    }
}
pub fn found() -> bool {
    folder().is_ok_and(|folder| folder.is_dir()) || find_program("claude").is_some()
}

/// Servers that Claude Code has registered for the person.
fn registered() -> Result<Value> {
    let folder = match env::var_os("CLAUDE_CONFIG_DIR") {
        Some(folder) => PathBuf::from(folder),
        None => user_folder()?,
    };
    let file = SharedFile::open(&folder.join(".claude.json"))?;
    let settings: Value = serde_json::from_str(file.current.as_deref().unwrap_or("{}"))
        .map_err(|_| text!("Cannot read {}", "No se puede leer {}", file.name()))?;
    Ok(settings["mcpServers"].clone())
}

/// Data folder of the current installation. The outer `None` means that there is none.
pub fn saved_home() -> Result<Option<Option<String>>> {
    let server = registered()?["memphia"].clone();
    Ok(is_memphia(&server["command"])
        .then(|| server["env"]["MEMPHIA_HOME"].as_str().map(str::to_owned)))
}

fn run(arguments: &[&str]) -> Result<Output> {
    let client = find_program("claude").ok_or(
        say!("The claude command was not found. Install Claude Code for the terminal and run memphia setup again", "No se encuentra el comando claude. Instala Claude Code para la terminal y repite memphia setup"),
    )?;
    Ok(Command::new(client)
        .current_dir(user_folder()?)
        .arg("mcp")
        .args(arguments)
        .output()?)
}

fn server(memphia: &Installation) -> Value {
    let mut server = json!({"command":memphia.executable,"args":["mcp"],"env":{}});
    if let Some(home) = &memphia.home {
        server["env"]["MEMPHIA_HOME"] = json!(home);
    }
    server
}
fn same_server(memphia: &Installation, saved: &Value) -> bool {
    let expected = server(memphia);
    let environment = match &saved["env"] {
        Value::Null => &json!({}),
        environment => environment,
    };
    ["command", "args"]
        .iter()
        .all(|key| saved[key] == expected[key])
        && *environment == expected["env"]
}

fn unregister() -> Result<()> {
    let output = run(&["remove", "memphia", "--scope", "user"])?;
    if output.status.success() {
        return Ok(());
    }
    Err(say!(
        "The server could not be removed. Use: claude mcp remove memphia --scope user",
        "No se pudo retirar el servidor. Usa: claude mcp remove memphia --scope user"
    )
    .into())
}
/// Returns whether it added the server.
fn register(memphia: &Installation) -> Result<bool> {
    let saved = registered()?["memphia"].clone();
    if same_server(memphia, &saved) {
        return Ok(false);
    }
    if !saved.is_null() {
        if !is_memphia(&saved["command"]) {
            return Err(say!(
                "There is already another server called memphia. Check it with: claude mcp get memphia",
                "Ya hay otro servidor llamado memphia. Revísalo con: claude mcp get memphia"
            )
            .into());
        }
        unregister()?;
    }
    let home = memphia
        .home
        .as_ref()
        .map(|home| format!("MEMPHIA_HOME={home}"));
    let mut arguments = vec!["add", "--scope", "user", "memphia"];
    if let Some(home) = &home {
        arguments.extend(["-e", home]);
    }
    arguments.extend(["--", &memphia.executable, "mcp"]);
    let output = run(&arguments)?;
    if output.status.success() {
        return Ok(true);
    }
    let reason = String::from_utf8_lossy(&output.stderr);
    Err(text!(
        "Claude Code did not register the server: {}",
        "Claude Code no registró el servidor: {}",
        reason.trim()
    )
    .into())
}

fn permissions() -> [Value; 6] {
    TOOLS.map(|tool| json!(format!("mcp__memphia__{tool}")))
}
fn add(memphia: &Installation, document: &mut Document) -> Result<()> {
    memphia.add_hooks(document, &HOOKS, &memphia.command())?;
    match memphia.allow_tools {
        Some(true) => {
            for rule in permissions() {
                if !document.elements(&PERMISSIONS)?.contains(&rule) {
                    document.append(&PERMISSIONS, &rule)?;
                }
            }
            Ok(())
        }
        Some(false) => remove_permissions(document),
        None => Ok(()),
    }
}
fn remove_permissions(document: &mut Document) -> Result<()> {
    for rule in permissions() {
        while let Some(index) = document
            .elements(&PERMISSIONS)?
            .iter()
            .position(|saved| *saved == rule)
        {
            document.remove(&PERMISSIONS, index)?;
        }
    }
    Ok(())
}
fn settings() -> Result<SharedFile> {
    SharedFile::open(&folder()?.join("settings.json"))
}

pub fn legacy_installed() -> bool {
    crate::repo::previous_profile().is_some_and(|name| {
        registered().is_ok_and(|servers| servers[name]["args"] == json!(["mcp"]))
    })
}

pub fn install(memphia: &Installation) -> Result<()> {
    let file = settings()?;
    let edited = file.document().and_then(|mut document| {
        add(memphia, &mut document)?;
        Ok(document)
    });
    let document = edited.map_err(|error| {
        let mut example = Document::parse(None).expect("empty document");
        let _ = add(memphia, &mut example);
        text!(
            "{error}. Nothing was changed. Add this to {}:\n{}",
            "{error}. No se ha cambiado. Añade esto en {}:\n{}",
            file.name(),
            example.text()
        )
    })?;
    let added = register(memphia)?;
    if let Err(error) = file.write(Some(document.text())) {
        if added {
            unregister()?;
        }
        return Err(error);
    }
    Ok(())
}

pub fn uninstall(memphia: &Installation) -> Result<()> {
    let file = settings()?;
    if file.current.is_some() {
        let mut document = file.document()?;
        memphia.remove_hooks(&mut document)?;
        remove_permissions(&mut document)?;
        file.write((!document.is_empty()?).then_some(document.text()))?;
    }
    if is_memphia(&registered()?["memphia"]["command"]) {
        unregister()?;
    }
    Ok(())
}

/// Explains the first difference with what `install` would leave.
pub fn check(memphia: &Installation) -> Result<()> {
    let saved = registered()?["memphia"].clone();
    if saved.is_null() {
        return Err(say!(
            "the server is not registered",
            "el servidor no está registrado"
        )
        .into());
    }
    if !same_server(memphia, &saved) {
        return Err(match saved["env"]["MEMPHIA_HOME"].as_str() {
            Some(home) if saved["command"] == json!(memphia.executable) => text!(
                "the server uses another data folder: {home}",
                "el servidor usa otra carpeta de datos: {home}"
            )
            .into(),
            _ => say!(
                "the registered server is different",
                "el servidor registrado es distinto"
            )
            .into(),
        });
    }
    let file = settings()?;
    let document = file.document()?;
    let mut expected = document.clone();
    add(memphia, &mut expected)?;
    if expected.text() != document.text() {
        return Err(say!(
            "the hooks are missing in settings.json",
            "faltan los hooks en settings.json"
        )
        .into());
    }
    Ok(())
}
