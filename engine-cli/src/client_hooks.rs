//! What Memphia writes in the user-level files of both clients.
use crate::{Result, files, json_edit::Document, repo};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Tools that the agent can use without asking. `propose` is left out on purpose.
pub const TOOLS: [&str; 6] = [
    "remember",
    "checkpoint",
    "recall",
    "search",
    "resume",
    "explain",
];
pub const TIMEOUT: u8 = 3;

/// Event and the tools it listens to.
pub type Hook = (&'static str, Option<&'static str>);

pub const PROGRAM: &str = if cfg!(windows) {
    "memphia.exe"
} else {
    "memphia"
};

pub struct Installation {
    /// Whether the agents use the tools without asking. `None` keeps what each client has.
    pub allow_tools: Option<bool>,
    pub executable: String,
    /// Only when the person chose another data folder.
    pub home: Option<String>,
}

impl Installation {
    pub fn current() -> Result<Self> {
        Ok(Self {
            allow_tools: None,
            executable: files::portable(&executable()?)?,
            home: repo::chosen_home()
                .map(|home| files::portable(&home))
                .transpose()?,
        })
    }
    pub fn marker(&self) -> String {
        format!("\"{}\" claude-hook", self.executable)
    }
    pub fn command(&self) -> String {
        match &self.home {
            Some(home) => format!("{} --home \"{home}\"", self.marker()),
            None => self.marker(),
        }
    }
    /// The folder may change, for example with another version of Node.
    fn owns(entry: &Value) -> bool {
        let marker = format!("/{PROGRAM}\" claude-hook");
        entry["hooks"].as_array().is_some_and(|hooks| {
            !hooks.is_empty()
                && hooks.iter().all(|hook| {
                    hook["command"]
                        .as_str()
                        .is_some_and(|command| command.contains(&marker))
                })
        })
    }

    pub fn position(&self, document: &Document, event: &str) -> Result<Option<usize>> {
        let entries = document.elements(&["hooks", event])?;
        Ok(entries.iter().position(Self::owns))
    }

    /// Keeps the position of every entry, because Codex remembers the accepted ones by it.
    pub fn add_hooks(&self, document: &mut Document, hooks: &[Hook], command: &str) -> Result<()> {
        for name in document.names(&["hooks"])? {
            let wanted = hooks.iter().any(|hook| hook.0 == name);
            let path = ["hooks", name.as_str()];
            let entries = document.elements(&path)?;
            let own = (0..entries.len()).filter(|index| Self::owns(&entries[*index]));
            for index in own
                .skip(usize::from(wanted))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
            {
                document.remove(&path, index)?;
            }
        }
        for (event, matcher) in hooks {
            let mut entry =
                json!({"hooks":[{"type":"command","command":command,"timeout":TIMEOUT}]});
            if let Some(matcher) = matcher {
                entry["matcher"] = json!(matcher);
            }
            let path = ["hooks", event];
            let entries = document.elements(&path)?;
            match entries.iter().position(Self::owns) {
                Some(index) if entries[index] == entry => (),
                Some(index) => document.replace(&path, index, &entry)?,
                None => document.append(&path, &entry)?,
            }
        }
        Ok(())
    }
    pub fn remove_hooks(&self, document: &mut Document) -> Result<()> {
        self.add_hooks(document, &[], "")
    }
}

/// Where `setup --install` keeps its copy.
pub fn installed_copy() -> Result<PathBuf> {
    let usual = repo::user_folder()?.join(".memphia/bin").join(PROGRAM);
    // A user folder that the clients cannot run from leaves the program with the chosen data.
    Ok(match repo::chosen_home() {
        Some(home) if files::portable(&usual).is_err() => home.join("bin").join(PROGRAM),
        _ => usual,
    })
}
/// The program that the clients run: the copy, or this same file when there is none.
pub fn executable() -> Result<PathBuf> {
    let copy = installed_copy()?;
    if copy.is_file() {
        return Ok(copy);
    }
    Ok(std::env::current_exe()?.canonicalize()?)
}
/// Whether a registered server runs Memphia, from any folder.
pub fn is_memphia(command: &Value) -> bool {
    command
        .as_str()
        .is_some_and(|command| command.ends_with(&format!("/{PROGRAM}")))
}

pub struct SharedFile {
    path: PathBuf,
    /// Without the byte order mark that some editors add, which is written back.
    pub current: Option<String>,
    marked: bool,
}

const MARK: char = '\u{feff}';
fn read_unmarked(path: &Path) -> Result<(Option<String>, bool)> {
    let text = files::read(path)?;
    let marked = text.as_ref().is_some_and(|text| text.starts_with(MARK));
    let text = text.map(|text| text.trim_start_matches(MARK).to_owned());
    Ok((text, marked))
}

impl SharedFile {
    /// Follows links, so a file kept in a dotfiles folder stays linked.
    pub fn open(path: &Path) -> Result<Self> {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        let (current, marked) = read_unmarked(&path)?;
        Ok(Self {
            path,
            current,
            marked,
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn name(&self) -> String {
        files::json_path(&self.path).unwrap_or_default()
    }
    pub fn document(&self) -> Result<Document> {
        Document::parse(self.current.as_deref())
            .map_err(|_| text!("{} is not plain JSON", "{} no es JSON simple", self.name()).into())
    }

    /// `None` deletes the file. The previous content is kept in the data folder.
    pub fn write(&self, text: Option<&str>) -> Result<()> {
        if text == self.current.as_deref() {
            return Ok(());
        }
        if let Some(previous) = &self.current {
            self.back_up(previous)?;
        }
        if read_unmarked(&self.path)?.0 != self.current {
            return Err(text!(
                "{} changed in the meantime. Run the command again",
                "{} cambió mientras tanto. Repite la orden",
                self.name()
            )
            .into());
        }
        match text {
            Some(text) => {
                fs::create_dir_all(
                    self.path
                        .parent()
                        .ok_or(say!("Invalid path", "Ruta inválida"))?,
                )?;
                let mark = if self.marked { "\u{feff}" } else { "" };
                files::save(&self.path, &format!("{mark}{text}"), self.current.is_none())
            }
            None => Ok(fs::remove_file(&self.path)?),
        }
    }
    fn back_up(&self, previous: &str) -> Result<()> {
        let folder = repo::database(None, true)?.with_file_name("client-backups");
        fs::create_dir_all(&folder)?;
        let name = self.path.file_name().and_then(|name| name.to_str());
        let moment = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        files::save(
            &folder.join(format!(
                "{moment}-{}",
                name.ok_or(say!("Invalid path", "Ruta inválida"))?
            )),
            previous,
            true,
        )
    }
}

/// Looks for a program like the shell does, and then where its own installer puts it.
pub fn find_program(name: &str) -> Option<PathBuf> {
    let names = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_owned()]
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let own = repo::user_folder().map(|folder| folder.join(".local/bin"));
    std::env::split_paths(&path)
        .chain(own)
        .flat_map(|folder| names.iter().map(move |name| folder.join(name)))
        .find(|candidate| candidate.is_file())
}
