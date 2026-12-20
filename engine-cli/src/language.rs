//! People read Memphia in the language of their computer. Agents always get English, which takes
//! fewer tokens.
use clap::Command;
use std::{env, process::Stdio, sync::OnceLock};

static SPANISH: OnceLock<bool> = OnceLock::new();

/// Chooses between an English and a Spanish text.
#[macro_export]
macro_rules! say {
    ($english:literal, $spanish:literal) => {
        if $crate::language::spanish() {
            $spanish
        } else {
            $english
        }
    };
}
/// The same as `say`, for texts with values inside.
#[macro_export]
macro_rules! text {
    ($english:literal, $spanish:literal $(, $value:expr)* $(,)?) => {
        if $crate::language::spanish() {
            format!($spanish $(, $value)*)
        } else {
            format!($english $(, $value)*)
        }
    };
}

/// For output that an agent or a program reads.
pub fn use_english() {
    let _ = SPANISH.set(false);
}
pub fn spanish() -> bool {
    *SPANISH.get_or_init(|| locale().is_some_and(|name| is_spanish(&name)))
}
fn is_spanish(locale: &str) -> bool {
    let language = locale.split(['-', '_', '.']).next().unwrap_or_default();
    language.eq_ignore_ascii_case("es")
}

fn locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|name| env::var(name).ok().filter(|value| !value.is_empty()))
        .or_else(windows_locale)
}
fn windows_locale() -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let program = std::path::PathBuf::from(env::var_os("SystemRoot")?).join("System32/reg.exe");
    let output = std::process::Command::new(program)
        .args([
            "query",
            r"HKCU\Control Panel\International",
            "/v",
            "LocaleName",
        ])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.split_whitespace().last().map(str::to_owned)
}

/// The core has no input or output, so its messages are translated here.
pub fn core_message(message: &str) -> &str {
    match message {
        "task_expired" => {
            return say!(
                "This task is finished or has expired. See the current ones with memphia tasks",
                "Esta tarea ya terminó o caducó. Consulta las vigentes con memphia tasks"
            );
        }
        "task_not_found" => {
            return say!(
                "No task is saved for this branch or ID. See the current ones with memphia tasks",
                "No hay ninguna tarea guardada para esta rama o ese ID. Consulta las vigentes con memphia tasks"
            );
        }
        _ => {}
    }
    if !spanish() {
        return message;
    }
    match message {
        "Use 1 to 400 visible characters in one line" => {
            "Se requieren 1 a 400 caracteres visibles en una línea"
        }
        "Possible secret. Remove it before saving" => "Posible secreto. Retíralo antes de guardar",
        "detached_head_use_task" => "HEAD separado. Indica el ID con --task",
        "Invalid task ID" => "ID de tarea inválido",
        "Too many entries in the checkpoint" => "Demasiadas entradas en el punto de control",
        other => other,
    }
}

pub fn translate_help(command: Command) -> Command {
    if !spanish() {
        return command;
    }
    let names: Vec<_> = command
        .get_subcommands()
        .map(|command| command.get_name().to_owned())
        .collect();
    let about = command
        .get_about()
        .and_then(|text| spanish_help(&text.to_string()));
    let mut command = command.mut_args(|argument| {
        match argument
            .get_help()
            .and_then(|text| spanish_help(&text.to_string()))
        {
            Some(help) => argument.help(help),
            None => argument,
        }
    });
    if let Some(about) = about {
        command = command.about(about);
    }
    for name in names {
        command = command.mut_subcommand(name, translate_help);
    }
    command
}
fn spanish_help(english: &str) -> Option<&'static str> {
    HELP.iter()
        .find(|(text, _)| *text == english)
        .map(|(_, spanish)| *spanish)
}

const HELP: &[(&str, &str)] = &[
    (
        "Inspect project memory",
        "Consultar la memoria del proyecto",
    ),
    ("List active rules", "Listar reglas activas"),
    ("List current tasks", "Listar tareas vigentes"),
    (
        "List proposals and imported hints to review",
        "Listar propuestas y pistas importadas por revisar",
    ),
    ("Print JSON for scripts", "Mostrar JSON para scripts"),
    ("Undo a revision", "Deshacer una revisión"),
    ("Back up all projects", "Copiar todos los proyectos"),
    ("Restore into a new profile", "Restaurar en un perfil nuevo"),
    ("Accept without asking", "Acepta sin preguntar"),
    (
        "File and literal fragment, up to eight times",
        "Archivo y fragmento literal, repetible hasta ocho veces",
    ),
    (
        "Install Memphia on this computer and connect it to Claude Code and Codex",
        "Instala Memphia en este equipo y lo conecta con Claude Code y Codex",
    ),
    (
        "Check the installation and say how to fix it",
        "Comprueba la instalación y dice cómo arreglarla",
    ),
    (
        "Prepare the current Git project. Rarely needed, because saving already does it",
        "Prepara el proyecto Git actual. No suele hacer falta, porque guardar ya lo prepara",
    ),
    (
        "Recover the memory of this project if the folder moved",
        "Recupera la memoria de este proyecto si la carpeta se movió",
    ),
    (
        "Start without memory in a folder that was moved or copied",
        "Empieza sin memoria en una carpeta movida o copiada",
    ),
    (
        "Turn Memphia off in this repository and keep its memory",
        "Desactiva Memphia en este repositorio y conserva su memoria",
    ),
    (
        "Turn Memphia on again in this repository",
        "Vuelve a activar Memphia en este repositorio",
    ),
    (
        "Save or finish the temporary progress of a task",
        "Guarda o termina el progreso temporal de una tarea",
    ),
    (
        "Read the task and check the commit and the files",
        "Recupera la tarea y comprueba el commit y los archivos",
    ),
    (
        "Copy a task to another worktree of the same project",
        "Copia explícitamente una tarea a otro worktree del mismo proyecto",
    ),
    (
        "Propose a rule from a task entry or a memory",
        "Propone una regla a partir de una entrada de la tarea o de un recuerdo",
    ),
    (
        "Save a hint or a direct instruction verified by the prompt hook",
        "Guarda una pista o una instrucción directa verificada por el hook de la petición",
    ),
    (
        "Gather context at startup, before writing a path or before a simple command",
        "Reúne contexto al iniciar, antes de escribir en una ruta o antes de un comando simple",
    ),
    (
        "Search words in the active rules and memories of the project",
        "Busca palabras en las reglas activas y los recuerdos del proyecto",
    ),
    (
        "Rebuild the index from the saved data",
        "Reconstruye el índice a partir de los datos guardados",
    ),
    (
        "Save the active rules and memories in a new file",
        "Guarda en un archivo nuevo las reglas activas y los recuerdos",
    ),
    (
        "Import proposals and isolated hints without activating them",
        "Importar propuestas y pistas aisladas sin activarlas",
    ),
    (
        "Serve an MCP client over standard input and output",
        "Atiende a un cliente MCP por la entrada y salida estándar",
    ),
    (
        "MCP settings and diagnostics for several accounts in Orca",
        "Configuración MCP y diagnóstico del piloto de Orca",
    ),
    (
        "List or delete the memories of the project",
        "Lista o borra los recuerdos del proyecto",
    ),
    (
        "Ask for approval. With --json it only saves a proposal",
        "Solicita aprobación. Con --json solo guarda una propuesta",
    ),
    (
        "Propose another scope for the active revision",
        "Propone cambiar el ámbito de la revisión activa",
    ),
    (
        "Show a proposal to approve, edit or reject",
        "Muestra una propuesta y permite aprobar, editar o rechazar",
    ),
    (
        "Explain withheld instructions without revealing their text",
        "Explica las discrepancias sin revelar el texto de las instrucciones",
    ),
    (
        "Include the last automatic delivery for this session",
        "Incluye la última entrega automática de esta sesión",
    ),
    (
        "List the revisions in order of creation",
        "Lista las revisiones en orden de creación",
    ),
    (
        "Delete a rule and its dependencies after confirming",
        "Elimina una unidad y sus dependencias tras confirmar",
    ),
    (
        "Check whether the active rules still match this worktree",
        "Comprueba la vigencia de las revisiones activas del worktree",
    ),
    (
        "Look up a path or the arguments of a command",
        "Consulta una ruta o los argumentos de un comando",
    ),
    (
        "Explain why a rule is included or left out",
        "Explica la inclusión o exclusión de una unidad",
    ),
    (
        "Arguments after --, for example --command -- pnpm test",
        "Argumentos estructurados tras --, por ejemplo --command -- pnpm test",
    ),
    (
        "Shell text limited to plain words",
        "Texto de shell limitado a palabras simples",
    ),
    (
        "The whole project. This is the default scope",
        "Todo el proyecto. Es el ámbito por defecto",
    ),
    (
        "Short-lived reference from the prompt hook",
        "Referencia temporal del hook de la petición",
    ),
    (
        "Turn identifier from the same hook",
        "Identificador de turno del mismo hook",
    ),
    ("Session that made the edit", "Sesión que hizo la edición"),
    (
        "Decision that states nothing verifiable about code",
        "Decisión sin afirmaciones verificables sobre código",
    ),
    (
        "A statement about code needs a citation",
        "Una afirmación sobre código requiere una cita",
    ),
    (
        "Line that proves the memory, up to eight times",
        "Línea que demuestra el recuerdo, repetible hasta ocho veces",
    ),
    (
        "Memory that this one replaces",
        "Recuerdo que queda sustituido por este",
    ),
    ("Delete this memory", "Borra el recuerdo indicado"),
    (
        "Print a local mcpServers block to import in Orca",
        "Imprime un bloque mcpServers local para importar en Orca",
    ),
    (
        "Successful MCP calls between checks",
        "Intervalo de comprobación en llamadas MCP correctas",
    ),
    (
        "Show local figures of this worktree without printing memories",
        "Muestra indicadores locales de este worktree sin volcar recuerdos",
    ),
    (
        "Remove Memphia from the clients and keep the memory",
        "Retira Memphia de los clientes y conserva la memoria",
    ),
    ("Leave the PATH as it is", "No cambia el PATH"),
    (
        "Defaults to the task of the current branch. Required on detached HEAD",
        "Si se omite, usa la tarea de la rama actual. Obligatorio con HEAD separado",
    ),
    (
        "Repeatable, like the other lists. Updates keep the lists you omit and '' empties one",
        "Repetible, como las demás listas. Al actualizar, las omitidas se conservan y '' las vacía",
    ),
    (
        "Relevant file, relative to the root of the repository",
        "Archivo relevante, relativo a la raíz del repositorio",
    ),
    (
        "UTF-8 JSON object from standard input",
        "Objeto JSON en UTF-8 por entrada estándar",
    ),
    (
        "Finish the task and delete its notes. Not allowed with pending work or blockers",
        "Da la tarea por terminada y borra sus notas. No admite pendientes ni bloqueos",
    ),
    (
        "0 to create. To update, use the version that resume returned",
        "0 para crear. Para actualizar, indica la versión devuelta por resume",
    ),
    (
        "Days since the last update (14 when created)",
        "Días desde la última actualización (14 al crear)",
    ),
    (
        "Root of another worktree of the same project",
        "Raíz de otro worktree del mismo proyecto",
    ),
    (
        "Propose the text of a memory instead of a task entry",
        "Propone el texto de un recuerdo en lugar de una entrada de tarea",
    ),
    (
        "objective or field:position, starting at 1 (for example progress:1)",
        "objective o campo:posición, empezando en 1 (por ejemplo progress:1)",
    ),
    (
        "Literal prefix of program and arguments, for example \"pnpm test\"",
        "Prefijo literal de ejecutable y argumentos, por ejemplo \"pnpm test\"",
    ),
    (
        "Start from the active revision and keep the fields you omit",
        "Parte de la revisión activa y conserva los campos omitidos",
    ),
    (
        "Statement for information only, never checked",
        "Declaración informativa sin verificación automática",
    ),
    (
        "ID of the active rule in conflict",
        "ID de la unidad activa en conflicto",
    ),
    (
        "ID of the active rule to retire on approval",
        "ID de la unidad activa que se retirará al aprobar",
    ),
    (
        "Drop the inherited relations in this proposal",
        "Elimina las relaciones heredadas en esta propuesta",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn only_spanish_locales_get_spanish() {
        for name in ["es", "es-ES", "es_MX.UTF-8"] {
            assert!(is_spanish(name), "{name}");
        }
        for name in ["", "C", "en-US", "est", "fr_FR.UTF-8"] {
            assert!(!is_spanish(name), "{name}");
        }
    }

    #[test]
    fn every_help_text_is_translated() {
        fn check(command: &Command) {
            let arguments = command
                .get_arguments()
                .filter_map(|argument| argument.get_help());
            for text in arguments.chain(command.get_about()) {
                assert!(spanish_help(&text.to_string()).is_some(), "{text}");
            }
            command.get_subcommands().for_each(check);
        }
        crate::Cli::command().get_subcommands().for_each(check);
    }
}
