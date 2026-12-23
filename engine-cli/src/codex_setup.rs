//! User-level connection with Codex: a marked block for the server, and the hooks next to others.
use crate::{
    Result,
    client_hooks::{Hook, Installation, SharedFile, TIMEOUT, TOOLS, find_program},
    json_edit::Document,
    repo::user_folder,
    sha256,
};
use serde_json::json;
use std::{
    env,
    path::{Path, PathBuf},
};

const BEGIN: &str = "# memphia:begin\n";
const END: &str = "# memphia:end\n";
const TOOL: &str = "[mcp_servers.memphia.tools.";
const HOOKS: [Hook; 4] = [
    ("SessionStart", None),
    ("UserPromptSubmit", None),
    ("PostToolUse", Some("apply_patch")),
    ("Stop", None),
];

fn folder() -> Result<PathBuf> {
    match env::var_os("CODEX_HOME") {
        Some(folder) => Ok(folder.into()),
        None => Ok(user_folder()?.join(".codex")),
    }
}
pub fn found() -> bool {
    folder().is_ok_and(|folder| folder.is_dir()) || find_program("codex").is_some()
}

/// Codex runs hooks with PowerShell on Windows, where a quoted path needs the call operator.
fn command(memphia: &Installation) -> String {
    let call = if cfg!(windows) { "& " } else { "" };
    format!("{call}{}", memphia.command())
}

/// A literal string, or a basic one when the value has an apostrophe.
fn quoted(value: &str) -> String {
    if value.contains('\'') {
        format!("\"{}\"", value.replace('"', "\\\""))
    } else {
        format!("'{value}'")
    }
}

/// `own` holds the tables of the previous installation, with the permissions of its tools.
fn block(memphia: &Installation, with_hooks: bool, own: &str) -> String {
    let executable = quoted(&memphia.executable);
    // No cwd: Codex then starts the server in the folder of each chat. A relative one
    // resolves from its own process, which one app shares between projects.
    let mut block =
        format!("{BEGIN}[mcp_servers.memphia]\ncommand = {executable}\nargs = ['mcp']\n");
    if let Some(home) = &memphia.home {
        block.push_str(&format!("env = {{ MEMPHIA_HOME = {} }}\n", quoted(home)));
    }
    match memphia.allow_tools {
        Some(true) => {
            for tool in TOOLS {
                block.push_str(&format!("{TOOL}{tool}]\napproval_mode = 'approve'\n"));
            }
        }
        Some(false) => (),
        None => {
            let saved = tables(own);
            block.extend(saved.into_iter().filter(|table| table.starts_with(TOOL)));
        }
    }
    if with_hooks {
        let command = quoted(&command(memphia));
        for (event, matcher) in HOOKS {
            block.push_str(&format!("[[hooks.{event}]]\n"));
            if let Some(matcher) = matcher {
                block.push_str(&format!("matcher = '{matcher}'\n"));
            }
            block.push_str(&format!(
                "[[hooks.{event}.hooks]]\ntype = 'command'\ncommand = {command}\ntimeout = {TIMEOUT}\n"
            ));
        }
    }
    block + END
}

/// Codex writes its own tables before the closing mark, so only the tables of Memphia are taken.
struct Split {
    rest: String,
    own: String,
}
fn split(text: &str) -> Result<Split> {
    let (mut rest, mut own) = (String::new(), String::new());
    let Some(start) = text.find(BEGIN) else {
        rest.push_str(text);
        return Ok(Split { rest, own });
    };
    let inside = start + BEGIN.len();
    let length = text[inside..].find(END).ok_or(say!(
        "The memphia block in config.toml is incomplete",
        "El bloque de memphia en config.toml está incompleto"
    ))?;
    let after = &text[inside + length + END.len()..];
    rest.push_str(&text[..start]);
    for table in tables(&text[inside..inside + length]) {
        let hook = table.trim_start().starts_with("[[hooks.") && table.contains(" claude-hook");
        if !hook && !is_server(&table) {
            rest.push_str(&table);
            continue;
        }
        for line in table.split_inclusive('\n') {
            let note = line.trim().is_empty() || line.trim_start().starts_with('#');
            if note { &mut rest } else { &mut own }.push_str(line);
        }
    }
    // Codex may save a permission outside the marks, where it would be left without its server.
    for table in tables(after) {
        if !is_server(&table) {
            rest.push_str(&table);
            continue;
        }
        let lines = table.split_inclusive('\n');
        own.extend(lines.filter(|line| !line.trim().is_empty()));
    }
    Ok(Split { rest, own })
}
fn is_server(table: &str) -> bool {
    let table = table.trim_start();
    table.starts_with("[mcp_servers.memphia]") || table.starts_with("[mcp_servers.memphia.")
}
/// Codex may save the tables in another order.
fn same_tables(one: &str, other: &str) -> bool {
    let sorted = |text| {
        let mut tables = tables(text);
        tables.sort();
        tables
    };
    sorted(one) == sorted(other)
}
/// Each hook stays with the event that contains it.
fn tables(text: &str) -> Vec<String> {
    let mut tables = vec![String::new()];
    for line in text.split_inclusive('\n') {
        let name = line.trim();
        let inner = name.starts_with("[[hooks.") && name.ends_with(".hooks]]");
        if name.starts_with('[') && !inner {
            tables.push(String::new());
        }
        if let Some(table) = tables.last_mut() {
            table.push_str(line);
        }
    }
    tables
}

/// Data folder of the current installation. The outer `None` means that there is none.
pub fn saved_home() -> Result<Option<Option<String>>> {
    let own = split(&Files::open()?.saved_config())?.own;
    let home = own.lines().find_map(|line| {
        let home = line
            .strip_prefix("env = { MEMPHIA_HOME = ")?
            .strip_suffix(" }")?;
        Some(home.get(1..home.len().checked_sub(1)?)?.to_owned())
    });
    Ok((!own.is_empty()).then_some(home))
}

fn has_line(text: &str, starts: &[&str]) -> bool {
    text.lines()
        .map(str::trim_start)
        .any(|line| starts.iter().any(|start| line.starts_with(start)))
}

struct Files {
    config: SharedFile,
    hooks: SharedFile,
}
/// New content of both files. `None` leaves the hooks file as it is or without one.
struct Plan {
    config: String,
    hooks: Option<Document>,
}

impl Files {
    fn open() -> Result<Self> {
        let folder = folder()?;
        Ok(Self {
            config: SharedFile::open(&folder.join("config.toml"))?,
            hooks: SharedFile::open(&folder.join("hooks.json"))?,
        })
    }
    fn saved_config(&self) -> String {
        let config = self.config.current.as_deref().unwrap_or_default();
        config.replace("\r\n", "\n")
    }

    fn plan(&self, memphia: &Installation) -> Result<Plan> {
        let saved = self.saved_config();
        let Split { rest, own } = split(&saved)?;
        if has_line(
            &rest,
            &["[mcp_servers.memphia]", "[mcp_servers.\"memphia\"]"],
        ) {
            return Err(say!(
                "there is already another server called memphia in config.toml",
                "ya hay otro servidor llamado memphia en config.toml"
            )
            .into());
        }
        // Tables written in one piece cannot be extended later in the file.
        if has_line(&rest, &["mcp_servers"]) {
            return Err(say!(
                "config.toml defines mcp_servers in a format that cannot be extended",
                "config.toml define mcp_servers en un formato que no se puede ampliar"
            )
            .into());
        }
        let closed = has_line(&rest, &["[hooks]", "hooks = {", "hooks={"]);
        let inline = self.hooks.current.is_none() && (closed || has_line(&rest, &["[[hooks."]));
        if inline && closed {
            return Err(say!(
                "config.toml defines hooks in a format that cannot be extended",
                "config.toml define hooks en un formato que no se puede ampliar"
            )
            .into());
        }
        let block = block(memphia, inline, &own);
        let config = if same_tables(&format!("{BEGIN}{own}{END}"), &block) {
            saved
        } else {
            let separator = if rest.is_empty() || rest.ends_with('\n') {
                ""
            } else {
                "\n"
            };
            format!("{rest}{separator}{block}")
        };
        let hooks = if inline {
            None
        } else {
            let mut document = self.hooks.document()?;
            memphia.add_hooks(&mut document, &HOOKS, &command(memphia))?;
            Some(document)
        };
        Ok(Plan { config, hooks })
    }
    /// Codex accepts both line endings, so the file keeps the one it had.
    fn write_config(&self, text: &str) -> Result<()> {
        let saved = self.config.current.as_deref();
        if text == self.saved_config() && saved.is_some() {
            return Ok(());
        }
        if saved.is_some_and(|saved| saved.contains("\r\n")) {
            return self.config.write(Some(&text.replace('\n', "\r\n")));
        }
        self.config.write((!text.is_empty()).then_some(text))
    }
}

pub fn legacy_installed() -> bool {
    crate::repo::previous_profile().is_some_and(|name| {
        Files::open()
            .is_ok_and(|files| has_line(&files.saved_config(), &[&format!("# {name}:begin")]))
    })
}

pub fn install(memphia: &Installation) -> Result<()> {
    let files = Files::open()?;
    let plan = files.plan(memphia).map_err(|error| {
        text!(
            "{error}. Nothing was changed. Add this to {}:\n{}",
            "{error}. No se ha cambiado nada. Añade esto en {}:\n{}",
            files.config.name(),
            block(memphia, true, "")
        )
    })?;
    files.write_config(&plan.config)?;
    match plan.hooks {
        Some(document) => files.hooks.write(Some(document.text())),
        None => Ok(()),
    }
}

pub fn uninstall(memphia: &Installation) -> Result<()> {
    let files = Files::open()?;
    let config = split(&files.saved_config())?.rest;
    if files.hooks.current.is_some() {
        let mut document = files.hooks.document()?;
        memphia.remove_hooks(&mut document)?;
        files
            .hooks
            .write((!document.is_empty()?).then_some(document.text()))?;
    }
    files.write_config(&config)
}

/// Explains the first difference with what `install` would leave.
pub fn check(memphia: &Installation) -> Result<()> {
    let files = Files::open()?;
    let saved = files.saved_config();
    if !saved.contains(BEGIN) {
        return Err(say!(
            "the server is not in config.toml",
            "el servidor no está en config.toml"
        )
        .into());
    }
    let plan = files.plan(memphia)?;
    if plan.config != saved {
        return Err(say!(
            "the settings in config.toml are different",
            "la configuración de config.toml es distinta"
        )
        .into());
    }
    if let Some(document) = plan.hooks
        && Some(document.text()) != files.hooks.current.as_deref()
    {
        return Err(say!(
            "the hooks are missing in hooks.json",
            "faltan los hooks en hooks.json"
        )
        .into());
    }
    Ok(())
}

/// `SessionStart` as `session_start`, the name that Codex uses in its saved state.
fn state_name(event: &str) -> String {
    let mut name = String::new();
    for letter in event.chars() {
        if letter.is_uppercase() && !name.is_empty() {
            name.push('_');
        }
        name.push(letter.to_ascii_lowercase());
    }
    name
}
/// The fingerprint that Codex saves when the person accepts a hook: its definition as sorted JSON.
fn accepted_hash(event: &str, matcher: Option<&str>, command: &str) -> String {
    let mut hook = json!({
        "event_name": state_name(event),
        "hooks": [{"async":false,"command":command,"timeout":TIMEOUT,"type":"command"}],
    });
    if let Some(matcher) = matcher {
        hook["matcher"] = json!(matcher);
    }
    format!("sha256:{}", sha256::hex(hook.to_string().as_bytes()))
}
/// Whether config.toml keeps this hook enabled and accepted with its current definition.
fn accepted(config: &str, source: &Path, event: &str, group: usize, hash: &str) -> bool {
    let position = format!(":{}:{group}:0", state_name(event));
    tables(config).iter().any(|table| {
        let mut lines = table.lines().map(str::trim);
        let key = lines
            .next()
            .and_then(|line| line.strip_prefix("[hooks.state."))
            .and_then(|line| line.strip_suffix(']'));
        let Some(key) = key else { return false };
        let key = match key.strip_prefix('\'') {
            Some(literal) => literal.trim_end_matches('\'').to_owned(),
            None => serde_json::from_str(key).unwrap_or_default(),
        };
        // The same file appears with both kinds of slashes, or through a link.
        let same_file = key
            .strip_suffix(&position)
            .and_then(|path| Path::new(path).canonicalize().ok())
            .is_some_and(|path| path == source);
        let lines: Vec<_> = lines.collect();
        same_file
            && lines.contains(&format!("trusted_hash = \"{hash}\"").as_str())
            && !lines.contains(&"enabled = false")
    })
}
/// Codex silently skips the hooks that the person has not accepted. This only reads its state.
fn hooks_accepted(memphia: &Installation) -> Result<bool> {
    let files = Files::open()?;
    let config = files.saved_config();
    let document = match &files.hooks.current {
        Some(_) => Some(files.hooks.document()?),
        None => None,
    };
    let command = command(memphia);
    for (event, matcher) in HOOKS {
        let (source, group) = match &document {
            Some(document) => (&files.hooks, memphia.position(document, event)?),
            None => {
                let header = format!("[[hooks.{event}]]");
                let groups = tables(&config)
                    .into_iter()
                    .filter(|table| table.trim_start().starts_with(&header))
                    .position(|table| table.contains(&memphia.marker()));
                (&files.config, groups)
            }
        };
        let hash = accepted_hash(event, matcher, &command);
        if !group.is_some_and(|group| accepted(&config, source.path(), event, group, &hash)) {
            return Ok(false);
        }
    }
    Ok(true)
}
pub fn reminder(memphia: &Installation) -> &'static str {
    if hooks_accepted(memphia).unwrap_or(false) {
        return "";
    }
    say!(
        " · accept the memphia hooks with /hooks. Until then Codex skips them and saves your rules only as hints",
        " · acepta los hooks de memphia con /hooks. Hasta entonces Codex los omite y guarda tus reglas solo como pistas"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_its_own_tables() {
        let own = "[mcp_servers.memphia]\ncommand = 'x'\n[[hooks.Stop]]\n[[hooks.Stop.hooks]]\ncommand = '\"x\" claude-hook'\n";
        let other = "\n# note\n[mcp_servers.other]\ncommand = 'foo'\n[hooks.state]\na = 1\n[[hooks.Stop]]\n[[hooks.Stop.hooks]]\ncommand = 'foo'\n";
        let text = format!(
            "model = 'x'\n{BEGIN}{own}{other}{END}[mcp_servers.memphia.tools.propose]\nb = 1\n[last]\n"
        );
        let parts = split(&text).unwrap();
        assert_eq!(parts.rest, format!("model = 'x'\n{other}[last]\n"));
        assert_eq!(
            parts.own,
            format!("{own}[mcp_servers.memphia.tools.propose]\nb = 1\n")
        );
        assert_eq!(split("model = 'x'\n").unwrap().rest, "model = 'x'\n");
        assert!(split(BEGIN).is_err());
    }

    #[test]
    fn the_answer_about_the_tools_is_applied() {
        let saved = "[mcp_servers.memphia.tools.recall]\napproval_mode = 'approve'\n";
        let approved = |allow_tools| {
            let memphia = Installation {
                allow_tools,
                executable: "/bin/memphia".into(),
                home: None,
            };
            block(&memphia, false, saved).matches("'approve'").count()
        };
        assert_eq!([Some(true), Some(false), None].map(approved), [6, 0, 1]);
    }

    #[test]
    fn reads_the_acceptance_that_codex_saves() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("hooks.json");
        std::fs::write(&file, "{}").unwrap();
        let source = file.canonicalize().unwrap();
        // Reported by Codex 0.179.0-alpha.5.1 for these two hooks.
        let command = "& \"C:/Users/me/.memphia/bin/memphia.exe\" claude-hook";
        let stop = "sha256:74d920ca2ec2ae48313c2924b34e14a3771950096a6336db117e55edb45ff4b3";
        let edit = "sha256:46c8889ff108a3c5d2cf77e675478508be00191e26a6ecb012cf46fbb0c7c81d";
        assert_eq!(accepted_hash("Stop", None, command), stop);
        assert_eq!(
            accepted_hash("PostToolUse", Some("apply_patch"), command),
            edit
        );

        let path = file.to_str().unwrap();
        let literal = format!("'{path}:stop:1:0'");
        let basic = format!("\"{}:stop:1:0\"", path.replace('\\', "\\\\"));
        let saved = |key: &str, lines: &str| {
            let text = format!("[hooks.state]\n\n[hooks.state.{key}]\n{lines}\n[last]\n");
            accepted(&text, &source, "Stop", 1, stop)
        };
        let trusted = format!("trusted_hash = \"{stop}\"\n");
        for key in [&literal, &basic] {
            assert!(saved(key, &format!("enabled = true\n{trusted}")));
            assert!(saved(key, &trusted));
            assert!(!saved(key, &format!("enabled = false\n{trusted}")));
            assert!(!saved(key, "enabled = true\n"));
            assert!(!saved(key, &format!("trusted_hash = \"{edit}\"\n")));
        }
        assert!(!saved(&literal.replace(":1:0", ":0:0"), &trusted));
        assert!(!saved(
            &literal.replace("hooks.json", "other.json"),
            &trusted
        ));
        assert!(!accepted("", &source, "Stop", 1, stop));
    }
}
