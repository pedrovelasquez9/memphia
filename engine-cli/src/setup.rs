//! One installation per computer: the executable, the data and the clients that are present.
use crate::{
    Result, claude_setup,
    client_hooks::{Installation, executable, find_program},
    codex_setup, display, files, repo, store,
    workflow::prompt,
};
use serde_json::json;
use std::{env, fs, io::IsTerminal, path::Path};
use tempfile::NamedTempFile;

#[derive(clap::Args)]
pub struct Setup {
    /// Accept without asking
    #[arg(long)]
    yes: bool,
    /// Remove Memphia from the clients and keep the memory
    #[arg(long)]
    remove: bool,
    /// Leave the PATH as it is
    #[arg(long)]
    no_path: bool,
}

pub struct Client {
    pub name: &'static str,
    pub found: fn() -> bool,
    install: fn(&Installation) -> Result<()>,
    uninstall: fn(&Installation) -> Result<()>,
    pub check: fn(&Installation) -> Result<()>,
    saved_home: fn() -> Result<Option<Option<String>>>,
    pub reminder: fn() -> &'static str,
}
pub const CLIENTS: [Client; 2] = [
    Client {
        name: "Claude Code",
        found: claude_setup::found,
        install: claude_setup::install,
        uninstall: claude_setup::uninstall,
        check: claude_setup::check,
        saved_home: claude_setup::saved_home,
        reminder: || "",
    },
    Client {
        name: "Codex",
        found: codex_setup::found,
        install: codex_setup::install,
        uninstall: codex_setup::uninstall,
        check: codex_setup::check,
        saved_home: codex_setup::saved_home,
        reminder: || {
            say!(
                " · accept the memphia hooks once with /hooks",
                " · acepta los hooks de memphia una vez con /hooks"
            )
        },
    },
];

/// Without `MEMPHIA_HOME` the installed folder is kept, so an update never hides the memory.
/// Returns the folder when this terminal would have used another one.
pub fn keep_data_folder() -> Result<Option<String>> {
    if repo::chosen_home().is_some() {
        return Ok(None);
    }
    let mut homes = vec![];
    for client in &CLIENTS {
        // A file that cannot be read is reported later by its own client.
        if let Ok(Some(home)) = (client.saved_home)()
            && !homes.contains(&home)
        {
            homes.push(home);
        }
    }
    if homes.len() > 1 {
        return Err(say!("Claude Code and Codex use different data folders. Set MEMPHIA_HOME to the one you want to keep and run memphia setup", "Claude Code y Codex usan carpetas de datos distintas. Define MEMPHIA_HOME con la que quieras conservar y ejecuta memphia setup").into());
    }
    let home = homes.pop().flatten();
    if let Some(home) = &home {
        repo::use_home(home.into());
    }
    Ok(home)
}

fn accepts(answer: &str) -> bool {
    matches!(
        answer.trim().to_lowercase().as_str(),
        "" | "s" | "si" | "sí" | "y" | "yes"
    )
}

/// Returns the text to show and whether everything went well.
pub fn run(arguments: &Setup, json: bool) -> Result<(String, bool)> {
    let clients: Vec<_> = CLIENTS.iter().filter(|client| (client.found)()).collect();
    let kept = keep_data_folder();
    if arguments.remove {
        return remove(&clients, arguments, json);
    }
    if codex_setup::legacy_installed() || claude_setup::legacy_installed() {
        return Err(say!(
            "An older integration is still connected. Run the previous executable with setup --remove, then run memphia setup. Your data is kept.",
            "Hay una integración anterior activa. Ejecuta el programa anterior con setup --remove y después memphia setup. Tus datos se conservan."
        ).into());
    }
    if clients.is_empty() {
        return Err(say!(
            "Neither Claude Code nor Codex was found. Install one and run memphia setup again",
            "No se encuentra Claude Code ni Codex. Instala uno y repite memphia setup"
        )
        .into());
    }
    kept?;
    if !arguments.yes && !confirmed(&clients, json)? {
        return Err(say!("Nothing was changed", "No se ha cambiado nada").into());
    }
    let target = executable()?;
    place(&target)?;
    let data = store::initialize()?;
    let installation = Installation::current()?;
    let mut steps = vec![];
    for client in &clients {
        let outcome = (client.install)(&installation);
        steps.push((client.name, (client.reminder)(), outcome));
    }
    let mut pending = None;
    if !arguments.no_path {
        match path_entry(&target, true) {
            Ok(Some(line)) => pending = Some(format!("! {line}")),
            outcome => steps.push((
                say!("memphia command", "Comando memphia"),
                say!(
                    " · open a new terminal to use it",
                    " · abre una terminal nueva para usarlo"
                ),
                outcome.map(|_| ()),
            )),
        }
    }
    let (mut lines, done) = report(&steps);
    lines.extend(pending);
    if done {
        lines.push(
            say!(
                "Done. Open a new session in any repository.",
                "Listo. Abre una sesión nueva en cualquier repositorio."
            )
            .into(),
        );
    } else {
        lines.push(
            say!(
                "Fix what failed and run memphia setup again.",
                "Corrige lo que falla y repite memphia setup."
            )
            .into(),
        );
    }
    let clients: Vec<_> = steps
        .iter()
        .map(|(name, _, outcome)| {
            json!({"name":name,"error":outcome.as_ref().err().map(ToString::to_string)})
        })
        .collect();
    let result = json!({"complete":done,"steps":clients,"data":files::json_path(&data)?});
    Ok((display(json, result, lines.join("\n")), done))
}

type Step = (&'static str, &'static str, Result<()>);
fn report(steps: &[Step]) -> (Vec<String>, bool) {
    let lines = steps.iter().map(|(name, reminder, outcome)| match outcome {
        Ok(()) => format!("✓ {name}{reminder}"),
        Err(error) => format!("✗ {name} · {error}"),
    });
    let done = steps.iter().all(|step| step.2.is_ok());
    (lines.collect(), done)
}

fn confirmed(clients: &[&Client], json: bool) -> Result<bool> {
    if json || !std::io::stdin().is_terminal() {
        return Err(say!(
            "Run memphia setup in a terminal or add --yes to accept",
            "Ejecuta memphia setup en una terminal o añade --yes para aceptar"
        )
        .into());
    }
    let names: Vec<_> = clients.iter().map(|client| client.name).collect();
    println!(
        "{}",
        text!(
            "Found: {}
Memphia will save and read memory in your Git repositories without asking you.
Direct project instructions can become active rules without another confirmation.
Retrieved text reaches the model provider.
To exclude a repository, run memphia off inside it.",
            "Encontrados: {}
Memphia podrá guardar y consultar memoria en tus repositorios Git sin preguntarte.
Las instrucciones directas de proyecto pueden activarse como reglas sin otra confirmación.
Los textos recuperados llegan al proveedor del modelo.
Para excluir un repositorio, usa memphia off dentro de él.",
            names.join(", ")
        )
    );
    Ok(accepts(&prompt(say!(
        "Continue? [Y/n]",
        "¿Continuar? [S/n]"
    ))?))
}

fn remove(clients: &[&Client], arguments: &Setup, json: bool) -> Result<(String, bool)> {
    let installation = Installation::current()?;
    let target = executable()?;
    let mut steps = vec![];
    for client in clients {
        steps.push((
            client.name,
            say!(" · removed", " · retirado"),
            (client.uninstall)(&installation),
        ));
    }
    if !arguments.no_path {
        let outcome = path_entry(&target, false).map(|_| ());
        steps.push(("PATH", say!(" · removed", " · retirado"), outcome));
    }
    let (mut lines, done) = report(&steps);
    let data = repo::database(None, true)?;
    let data = files::json_path(data.parent().ok_or(say!("Invalid path", "Ruta inválida"))?)?;
    lines.push(text!(
        "The memory stays in {data} and the program in {}. You can delete them yourself.",
        "La memoria se conserva en {data} y el programa en {}. Puedes borrarlos a mano.",
        files::json_path(&target)?
    ));
    let result = json!({"complete":done,"data":data});
    Ok((display(json, result, lines.join("\n")), done))
}

/// Copies this program to its stable place. Windows can rename a running program, not replace it.
fn place(target: &Path) -> Result<()> {
    let source = env::current_exe()?.canonicalize()?;
    let folder = target
        .parent()
        .ok_or(say!("Invalid path", "Ruta inválida"))?;
    fs::create_dir_all(folder)?;
    for entry in fs::read_dir(folder)?.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with("memphia.old-")
        {
            let _ = fs::remove_file(entry.path());
        }
    }
    let same = target.canonicalize().is_ok_and(|target| target == source);
    if same || fs::read(&source)? == fs::read(target).unwrap_or_default() {
        return Ok(());
    }
    let copy = NamedTempFile::new_in(folder)?.into_temp_path();
    fs::copy(&source, &copy)?;
    let old = folder.join(format!("memphia.old-{}.exe", std::process::id()));
    let moved = cfg!(windows) && target.exists();
    if moved {
        fs::rename(target, &old)?;
    }
    if let Err(error) = copy.persist(target) {
        if moved {
            fs::rename(&old, target)?;
        }
        return Err(error.into());
    }
    Ok(())
}

fn on_path(folder: &Path) -> bool {
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path).any(|entry| entry == folder)
}

/// Returns what the person has to do when it cannot be done here.
#[cfg(windows)]
fn path_entry(target: &Path, add: bool) -> Result<Option<String>> {
    edit_path(
        "Environment",
        target
            .parent()
            .ok_or(say!("Invalid path", "Ruta inválida"))?,
        add,
    )?;
    Ok(None)
}

/// Keeps the variables and the type of the saved value, which `setx` would lose.
#[cfg(windows)]
fn edit_path(key: &str, folder: &Path, add: bool) -> Result<()> {
    const SCRIPT: &str = r"
$ErrorActionPreference = 'Stop'
$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($env:MEMPHIA_KEY)
$path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$kind = if ($key.GetValueNames() -contains 'Path') { $key.GetValueKind('Path') } else { 'ExpandString' }
$entries = @($path -split ';')
$present = @($entries | Where-Object { $_.TrimEnd('\') -eq $env:MEMPHIA_ENTRY }).Count -gt 0
if ($env:MEMPHIA_ADD -eq 'yes' -and -not $present) {
  $path = if ($path) { $path.TrimEnd(';') + ';' + $env:MEMPHIA_ENTRY } else { $env:MEMPHIA_ENTRY }
} elseif ($env:MEMPHIA_ADD -ne 'yes' -and $present) {
  $path = @($entries | Where-Object { $_.TrimEnd('\') -ne $env:MEMPHIA_ENTRY }) -join ';'
} else { exit 0 }
$key.SetValue('Path', $path, $kind)
[Environment]::SetEnvironmentVariable('MEMPHIA_PATH_CHANGED', $null, 'User')
";
    let system =
        env::var_os("SystemRoot").ok_or(say!("SystemRoot is missing", "Falta SystemRoot"))?;
    let shell = Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let folder = files::json_path(folder)?.replace('/', "\\");
    let output = std::process::Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("MEMPHIA_KEY", key)
        .env("MEMPHIA_ENTRY", &folder)
        .env("MEMPHIA_ADD", if add { "yes" } else { "no" })
        .stdin(std::process::Stdio::null())
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(text!(
        "the PATH could not be changed. Add this folder yourself: {folder}",
        "no se pudo cambiar el PATH. Hazlo a mano con esta carpeta: {folder}"
    )
    .into())
}

/// Uses the folder that most systems already search. It never edits the files of the shell.
#[cfg(unix)]
fn path_entry(target: &Path, add: bool) -> Result<Option<String>> {
    let folder = repo::user_folder()?.join(".local/bin");
    let link = folder.join("memphia");
    let own = fs::read_link(&link).is_ok_and(|saved| saved == target);
    if !add {
        if own {
            fs::remove_file(link)?;
        }
        return Ok(None);
    }
    let bin = target
        .parent()
        .ok_or(say!("Invalid path", "Ruta inválida"))?;
    if own || on_path(bin) {
        return Ok(None);
    }
    if folder.is_dir() && on_path(&folder) && link.symlink_metadata().is_err() {
        std::os::unix::fs::symlink(target, link)?;
        return Ok(None);
    }
    Ok(Some(text!(
        "To use the memphia command, add this line to the startup file of your terminal: export PATH=\"{}:$PATH\"",
        "Para usar el comando memphia, añade esta línea al archivo de inicio de tu terminal: export PATH=\"{}:$PATH\"",
        files::json_path(bin)?
    )))
}

/// The command may exist although this terminal was opened before `setup`.
pub fn command_available() -> bool {
    find_program("memphia").is_some()
        || executable().is_ok_and(|target| target.parent().is_some_and(on_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_means_yes() {
        for yes in ["", "s", "S", "Sí", " si ", "y"] {
            assert!(accepts(yes), "{yes}");
        }
        for no in ["n", "no", "x", "PERMITIR"] {
            assert!(!accepts(no), "{no}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_saved_path_keeps_its_variables() {
        let key = format!(r"Software\MemphiaTest-{}", std::process::id());
        let registry = |arguments: &[&str]| {
            let output = std::process::Command::new("reg")
                .args(arguments)
                .output()
                .unwrap();
            String::from_utf8_lossy(&output.stdout).into_owned()
        };
        let full = format!(r"HKCU\{key}");
        let original = r"%USERPROFILE%\bin;C:\Other";
        registry(&[
            "add",
            &full,
            "/v",
            "Path",
            "/t",
            "REG_EXPAND_SZ",
            "/d",
            original,
            "/f",
        ]);
        let saved = || registry(&["query", &full, "/v", "Path"]);
        let folder = Path::new(r"C:\Users\someone\.memphia\bin");
        edit_path(&key, folder, true).unwrap();
        edit_path(&key, folder, true).unwrap();
        let added = saved();
        edit_path(&key, folder, false).unwrap();
        let removed = saved();
        registry(&["delete", &full, "/f"]);
        assert!(added.contains(&format!(
            r"REG_EXPAND_SZ    {original};C:\Users\someone\.memphia\bin"
        )));
        assert_eq!(added.matches(".memphia").count(), 1);
        assert!(removed.trim_end().ends_with(original), "{removed}");
    }
}
