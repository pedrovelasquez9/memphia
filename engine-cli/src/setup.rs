//! One installation per computer: the executable, the data and the clients that are present.
use crate::{
    Result, claude_setup,
    client_hooks::{Installation, TOOLS, executable, installed_copy},
    codex_setup, display, files, repo, store,
    workflow::prompt,
};
use serde_json::json;
use std::{env, fs, io::IsTerminal, path::Path};
use tempfile::NamedTempFile;

#[derive(clap::Args)]
pub struct Setup {
    /// Connect the clients without asking. The tools keep their permissions
    #[arg(long)]
    yes: bool,
    /// Let the agents use the memory tools without asking each time
    #[arg(long)]
    allow_tools: bool,
    /// Keep a copy of this program in ~/.memphia/bin, or update it
    #[arg(long)]
    install: bool,
    /// Remove Memphia from the clients and keep the memory
    #[arg(long)]
    remove: bool,
    /// Do not link the command or explain how to add it to the PATH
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
    pub reminder: fn(&Installation) -> &'static str,
}
pub const CLIENTS: [Client; 2] = [
    Client {
        name: "Claude Code",
        found: claude_setup::found,
        install: claude_setup::install,
        uninstall: claude_setup::uninstall,
        check: claude_setup::check,
        saved_home: claude_setup::saved_home,
        reminder: |_| "",
    },
    Client {
        name: "Codex",
        found: codex_setup::found,
        install: codex_setup::install,
        uninstall: codex_setup::uninstall,
        check: codex_setup::check,
        saved_home: codex_setup::saved_home,
        reminder: codex_setup::reminder,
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

/// Enter alone is not an answer.
fn answer(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().as_str() {
        "s" | "si" | "sí" | "y" | "yes" => Some(true),
        "n" | "no" => Some(false),
        _ => None,
    }
}
/// Without a clear answer nothing is accepted.
fn ask(question: &str) -> Result<bool> {
    for _ in 0..3 {
        if let Some(accepted) = answer(&prompt(question)?) {
            return Ok(accepted);
        }
    }
    Ok(false)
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
    if !arguments.install {
        can_run_from_here()?;
    }
    let mut allow_tools = arguments.allow_tools.then_some(true);
    if !arguments.yes {
        if !confirmed(&clients, arguments, json)? {
            return Err(say!("Nothing was changed", "No se ha cambiado nada").into());
        }
        if allow_tools.is_none() {
            allow_tools = Some(tools_allowed()?);
        }
    }
    let copy = installed_copy()?;
    if arguments.install {
        place(&copy)?;
    }
    let installation = Installation {
        allow_tools,
        ..Installation::current()?
    };
    let data = store::initialize()?;
    let mut steps = vec![];
    for client in &clients {
        let outcome = (client.install)(&installation);
        steps.push((client.name, (client.reminder)(&installation), outcome));
    }
    let mut pending = None;
    // A program that npm keeps already has its command.
    if !arguments.no_path && copy.is_file() {
        match path_entry(&copy, true) {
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
    if allow_tools.is_none() {
        lines.push(
            say!(
                "· The permissions of the memory tools did not change. To let the agents use them without asking: memphia setup --allow-tools",
                "· Los permisos de las herramientas de memoria no han cambiado. Para que los agentes las usen sin preguntar: memphia setup --allow-tools"
            )
            .into(),
        );
    }
    if done {
        lines.push(
            say!(
                "Done. Open a new session in any repository. To check the installation: memphia doctor",
                "Listo. Abre una sesión nueva en cualquier repositorio. Para comprobar la instalación: memphia doctor"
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

fn confirmed(clients: &[&Client], arguments: &Setup, json: bool) -> Result<bool> {
    if json || !std::io::stdin().is_terminal() {
        return Err(say!(
            "Run memphia setup in a terminal or add --yes to accept",
            "Ejecuta memphia setup en una terminal o añade --yes para aceptar"
        )
        .into());
    }
    let names: Vec<_> = clients.iter().map(|client| client.name).collect();
    let program = if arguments.install {
        installed_copy()?
    } else {
        executable()?
    };
    println!(
        "{}",
        text!(
            "Found: {}
Their user settings will get an MCP server and hooks. The hooks run this program when a session starts, with each message, after a file is read or edited and at the end of each turn: {}
Memphia will save and read memory in your Git repositories.
Direct project instructions can become active rules without another confirmation.
Retrieved text reaches the model provider.
To exclude a repository, run memphia off inside it.",
            "Encontrados: {}
En su configuración de usuario se añadirán un servidor MCP y hooks. Los hooks ejecutan este programa al empezar una sesión, con cada mensaje, tras leer o editar un archivo y al final de cada turno: {}
Memphia podrá guardar y consultar memoria en tus repositorios Git.
Las instrucciones directas de proyecto pueden activarse como reglas sin otra confirmación.
Los textos recuperados llegan al proveedor del modelo.
Para excluir un repositorio, usa memphia off dentro de él.",
            names.join(", "),
            files::json_path(&program)?
        )
    );
    ask(say!("Connect them? [y/n]", "¿Conectarlos? [s/n]"))
}
fn tools_allowed() -> Result<bool> {
    println!(
        "{}",
        text!(
            "The agents can use {} without asking you each time. If you say no, each client asks as usual.",
            "Los agentes pueden usar {} sin preguntarte cada vez. Si dices que no, cada cliente pregunta como de costumbre.",
            TOOLS.join(", ")
        )
    );
    ask(say!(
        "Allow these tools? [y/n]",
        "¿Permitir estas herramientas? [s/n]"
    ))
}

fn same_program(target: &Path) -> Result<bool> {
    let source = env::current_exe()?.canonicalize()?;
    let same = target.canonicalize().is_ok_and(|target| target == source);
    Ok(same || fs::read(&source)? == fs::read(target).unwrap_or_default())
}
/// Folders that npx and pnpm dlx may empty at any time.
fn is_temporary(program: &Path) -> bool {
    program
        .components()
        .any(|part| part.as_os_str() == "_npx" || part.as_os_str() == "dlx")
}
/// Without `--install` the clients run this same file, so it must stay where it is.
fn can_run_from_here() -> Result<()> {
    let copy = installed_copy()?;
    if copy.is_file() {
        if same_program(&copy)? {
            return Ok(());
        }
        return Err(text!(
            "The clients run another copy of Memphia, in {}. To replace it with this one: memphia setup --install",
            "Los clientes ejecutan otra copia de Memphia, en {}. Para sustituirla por esta: memphia setup --install",
            files::json_path(&copy)?
        )
        .into());
    }
    if is_temporary(&env::current_exe()?.canonicalize()?) {
        return Err(text!(
            "This program is in a temporary folder. Install the package with npm install -g and run memphia setup, or repeat with setup --install to keep a copy in {}",
            "Este programa está en una carpeta temporal. Instala el paquete con npm install -g y ejecuta memphia setup, o repite con setup --install para guardar una copia en {}",
            files::json_path(&copy)?
        )
        .into());
    }
    Ok(())
}

fn remove(clients: &[&Client], arguments: &Setup, json: bool) -> Result<(String, bool)> {
    let installation = Installation::current()?;
    let copy = installed_copy()?;
    let mut steps = vec![];
    for client in clients {
        steps.push((
            client.name,
            say!(" · removed", " · retirado"),
            (client.uninstall)(&installation),
        ));
    }
    let mut pending = None;
    if !arguments.no_path {
        match path_entry(&copy, false) {
            Ok(Some(line)) => pending = Some(format!("! {line}")),
            outcome => steps.push((
                "PATH",
                say!(" · removed", " · retirado"),
                outcome.map(|_| ()),
            )),
        }
    }
    let (mut lines, done) = report(&steps);
    lines.extend(pending);
    let data = repo::database(None, true)?;
    let data = files::json_path(data.parent().ok_or(say!("Invalid path", "Ruta inválida"))?)?;
    lines.push(text!(
        "The memory stays in {data} and the program in {}. You can delete them yourself.",
        "La memoria se conserva en {data} y el programa en {}. Puedes borrarlos a mano.",
        installation.executable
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
    if same_program(target)? {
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

/// Returns what the person has to do. Memphia never edits the PATH of Windows.
#[cfg(windows)]
fn path_entry(target: &Path, add: bool) -> Result<Option<String>> {
    let folder = target
        .parent()
        .ok_or(say!("Invalid path", "Ruta inválida"))?;
    let shown = files::json_path(folder)?.replace('/', "\\");
    if add {
        return Ok(crate::client_hooks::find_program("memphia").is_none().then(|| text!(
            "To use the memphia command, open “Edit environment variables for your account” in Windows and add this folder to Path: {shown}",
            "Para usar el comando memphia, abre «Editar las variables de entorno de esta cuenta» en Windows y añade esta carpeta a Path: {shown}"
        )));
    }
    Ok(on_path(folder).then(|| text!(
        "This folder is still in your PATH. If you delete the program, remove it there too: {shown}",
        "Esta carpeta sigue en tu PATH. Si borras el programa, quítala también de ahí: {shown}"
    )))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_answer_counts() {
        for yes in ["s", "S", "Sí", " si ", "y"] {
            assert_eq!(answer(yes), Some(true), "{yes}");
        }
        for no in ["n", "no"] {
            assert_eq!(answer(no), Some(false), "{no}");
        }
        for unclear in ["", " ", "x", "PERMITIR"] {
            assert_eq!(answer(unclear), None, "{unclear}");
        }
    }
}
