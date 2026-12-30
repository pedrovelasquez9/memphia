use crate::Result;
use memphia_core::Issue;
use std::{
    env, fs,
    io::Write,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};

pub struct Repo {
    pub root: PathBuf,
    pub common: PathBuf,
    pub tree: PathBuf,
}
/// Lives in the common Git folder, so it covers every worktree and Git never sees it.
const EXCLUDED: &str = "memphia-off";
// Only a local, opt-in profile can select an earlier database or Git markers.
static PREVIOUS: OnceLock<String> = OnceLock::new();

pub fn load_previous_profile() -> Result<()> {
    let Ok(home) = user_folder() else {
        return Ok(());
    };
    let Some(value) = crate::files::read(&home.join(".memphia/previous-profile"))? else {
        return Ok(());
    };
    let name = value.trim();
    if !(1..=32).contains(&name.len())
        || name == "memphia"
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || !name.as_bytes()[0].is_ascii_lowercase()
    {
        return Err(say!("Invalid previous profile", "Perfil anterior no válido").into());
    }
    let _ = PREVIOUS.set(name.to_owned());
    Ok(())
}

pub fn previous_profile() -> Option<&'static str> {
    PREVIOUS.get().map(String::as_str)
}

fn exclusions(common: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    std::iter::once(common.join(EXCLUDED))
        .chain(previous_profile().map(|name| common.join(format!("{name}-off"))))
}

/// The identifier that a Git folder carries, wherever the folder is now.
pub fn identity(common: &Path) -> Result<Option<String>> {
    let token = match crate::files::read(&common.join("memphia-id"))? {
        Some(token) => Some(token),
        None => match previous_profile() {
            Some(name) => crate::files::read(&common.join(format!("{name}-id")))?,
            None => None,
        },
    };
    if token
        .as_ref()
        .is_some_and(|token| token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(say!(
            "Invalid Memphia identifier",
            "Identificador de Memphia inválido"
        )
        .into());
    }
    Ok(token)
}

/// Folder where the client was opened when it is not a repository but contains some.
#[derive(Default)]
pub struct Workspace {
    pub folder: PathBuf,
    pub names: Vec<String>,
}
impl Workspace {
    pub fn new(folder: PathBuf) -> Self {
        let names = repositories(&folder);
        Self { folder, names }
    }
    /// Repository that contains a file, which may not exist yet or any more.
    pub fn owner(&self, file: &Path) -> Option<&str> {
        let file = std::path::absolute(file).ok()?;
        let existing = file.ancestors().find_map(|path| path.canonicalize().ok())?;
        let inside = existing.strip_prefix(&self.folder).ok()?;
        let first = inside.components().next()?.as_os_str();
        let name = self.names.iter().find(|name| first == name.as_str())?;
        Some(name)
    }
}

/// Repositories directly inside a folder that is not one itself. The names come from the disk and
/// reach the agent, so the unusual ones are left out.
pub fn repositories(folder: &Path) -> Vec<String> {
    const MAX_REPOSITORIES: usize = 40;
    const MAX_NAME: usize = 80;
    let Ok(entries) = fs::read_dir(folder) else {
        return vec![];
    };
    let mut names: Vec<_> = entries
        .flatten()
        .filter(|entry| {
            let git = entry.path().join(".git");
            git.exists() && !git.join(EXCLUDED).exists()
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.len() <= MAX_NAME && !name.chars().any(char::is_control))
        .collect();
    names.sort();
    names.truncate(MAX_REPOSITORIES);
    names
}

impl Repo {
    /// Hash bytes without filters, files or writing an object.
    pub(crate) fn digest(&self, data: &[u8]) -> std::result::Result<String, Issue> {
        let mut child = git(&self.root)
            .args(["hash-object", "--no-filters", "--stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Issue::ReadError)?;
        let written = child.stdin.take().ok_or(Issue::ReadError)?.write_all(data);
        let out = child.wait_with_output().map_err(|_| Issue::ReadError)?;
        if written.is_err() || !out.status.success() {
            return Err(Issue::ReadError);
        }
        Ok(String::from_utf8(out.stdout)
            .map_err(|_| Issue::ReadError)?
            .trim()
            .into())
    }

    pub fn detect() -> Result<Self> {
        Self::at(Path::new("."))
    }
    pub fn at(dir: &Path) -> Result<Self> {
        Self::find(dir)?.ok_or_else(|| {
            say!(
                "A Git working folder is needed",
                "Se necesita un directorio de trabajo Git"
            )
            .into()
        })
    }
    /// `None` outside a Git working directory, where Memphia has nothing to do.
    pub fn find(dir: &Path) -> Result<Option<Self>> {
        let output = git(dir)
            .args([
                "rev-parse",
                "--path-format=absolute",
                "--show-toplevel",
                "--git-common-dir",
                "--git-dir",
            ])
            .output()?;
        if !output.status.success() {
            return Ok(None);
        }
        let paths = std::str::from_utf8(&output.stdout)?
            .lines()
            .map(fs::canonicalize)
            .collect::<std::io::Result<Vec<_>>>()?;
        let [root, common, tree] = paths
            .try_into()
            .map_err(|_| say!("Ambiguous Git identity", "Identidad Git ambigua"))?;
        Ok(Some(Self { root, common, tree }))
    }

    pub fn enabled(&self) -> bool {
        exclusions(&self.common).all(|path| !path.exists())
    }
    /// A home folder kept in Git contains the data of Memphia, which must stay out of any repository.
    pub fn holds_data(&self) -> bool {
        data_folder().is_ok_and(|(_, existing)| self.contains(&existing))
    }
    pub fn usable(&self) -> bool {
        self.enabled() && !self.holds_data()
    }
    pub(crate) fn contains(&self, path: &Path) -> bool {
        path.starts_with(&self.root) || path.starts_with(&self.common)
    }
    pub fn enable(&self, enabled: bool) -> Result<()> {
        let marker = self.common.join(EXCLUDED);
        if enabled == self.enabled() {
            return Ok(());
        }
        if enabled {
            for path in exclusions(&self.common) {
                if path.try_exists()? {
                    fs::remove_file(path)?;
                }
            }
        } else {
            fs::write(marker, "")?;
        }
        Ok(())
    }

    pub fn create_identity(&self, db: &rusqlite::Connection) -> Result<String> {
        let token: String = db.query_row("SELECT hex(randomblob(16))", [], |row| row.get(0))?;
        crate::files::save(&self.common.join("memphia-id"), &token, true)?;
        Ok(token)
    }

    pub fn branch(&self) -> Result<Option<String>> {
        Ok(self
            .branch_ref()?
            .map(|s| s.trim_start_matches("refs/heads/").to_owned()))
    }

    pub fn branch_ref(&self) -> Result<Option<String>> {
        // Starting Git is slow on Windows. A repository that keeps its references elsewhere writes
        // a placeholder with a component that Git does not allow in names.
        if let Ok(Some(head)) = crate::files::read(&self.tree.join("HEAD"))
            && let Some(name) = head.trim_end().strip_prefix("ref: refs/heads/")
            && !name.starts_with('.')
        {
            return Ok(Some(format!("refs/heads/{name}")));
        }
        let output = git(&self.root)
            .args(["symbolic-ref", "-q", "HEAD"])
            .output()?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8(output.stdout)?
                    .trim_end_matches(['\r', '\n'])
                    .to_owned(),
            )),
            Some(1) => Ok(None),
            _ => Err(say!(
                "The current branch could not be identified",
                "No se pudo identificar la rama actual"
            )
            .into()),
        }
    }

    // Asking about an entry that exists avoids creating probe files.
    pub fn case_insensitive(&self) -> bool {
        let git = self.root.join(".git").canonicalize();
        let alias = self.root.join(".GIT").canonicalize();
        matches!((git,alias),(Ok(a),Ok(b)) if a==b)
    }
    pub fn relative(&self, input: &Path) -> Result<String> {
        if input.as_os_str().is_empty() {
            return Err(say!("Empty path", "Ruta vacía").into());
        }
        let mut path = if input.is_absolute() {
            PathBuf::new()
        } else {
            env::current_dir()?.canonicalize()?
        };
        for component in input.components() {
            match component {
                Component::ParentDir => {
                    if !path.pop() {
                        return Err(say!("Path outside the repository", "Ruta externa").into());
                    }
                }
                Component::CurDir => continue,
                Component::Normal(name) => {
                    let part = name
                        .to_str()
                        .ok_or(say!("The path is not UTF-8", "Ruta no UTF-8"))?;
                    if part.chars().any(char::is_control)
                        || (cfg!(windows) && (part.contains(':') || part.ends_with(['.', ' '])))
                    {
                        return Err(say!("Unsupported path segment", "Segmento no admitido").into());
                    }
                    path.push(name);
                    match path.symlink_metadata() {
                        Ok(_) => path = path.canonicalize()?,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                        Err(e) => return Err(e.into()),
                    }
                }
                _ if input.is_absolute() => path.push(component),
                _ => return Err(say!("Ambiguous path", "Ruta ambigua").into()),
            }
        }
        let relative = path
            .strip_prefix(&self.root)
            .map_err(|_| say!("Path outside the repository", "Ruta externa al repositorio"))?;
        Ok(relative
            .iter()
            .map(|p| {
                p.to_str()
                    .ok_or(say!("The path is not UTF-8", "Ruta no UTF-8"))
            })
            .collect::<std::result::Result<Vec<_>, _>>()?
            .join("/"))
    }
}

static HOME: OnceLock<PathBuf> = OnceLock::new();

/// Hooks receive the data folder as an argument, because the client may not have the variable.
pub fn use_home(home: PathBuf) {
    let _ = HOME.set(home);
}
pub fn chosen_home() -> Option<PathBuf> {
    HOME.get()
        .cloned()
        .or_else(|| env::var_os("MEMPHIA_HOME").map(PathBuf::from))
        .or_else(|| {
            previous_profile().and_then(|name| {
                env::var_os(format!("{}_HOME", name.to_ascii_uppercase())).map(PathBuf::from)
            })
        })
}
pub fn user_folder() -> Result<PathBuf> {
    // Packaged Windows apps see a private copy of AppData, so agents would not share it.
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .ok_or_else(|| say!("Set MEMPHIA_HOME", "Define MEMPHIA_HOME").into())
}

/// The data folder, and the part of its path that already exists.
fn data_folder() -> Result<(PathBuf, PathBuf)> {
    let home = match chosen_home() {
        Some(home) => home,
        None => {
            // Reuse an existing installation in place, including its SQLite sidecars.
            let user = user_folder()?;
            let current = user.join(".memphia");
            if let Some(name) = previous_profile()
                && !current.join("memphia.db").try_exists()?
                && user.join(format!(".{name}/{name}.db")).try_exists()?
            {
                user.join(format!(".{name}"))
            } else {
                current
            }
        }
    };
    if !home.is_absolute() {
        return Err(say!(
            "MEMPHIA_HOME must be an absolute path",
            "MEMPHIA_HOME debe ser absoluto"
        )
        .into());
    }
    let existing = home
        .ancestors()
        .find(|p| p.exists())
        .ok_or(say!(
            "The data folder cannot be accessed",
            "Directorio de datos inaccesible"
        ))?
        .canonicalize()?;
    Ok((home, existing))
}

pub fn database(repo: Option<&Repo>, init: bool) -> Result<PathBuf> {
    let inside = |path: &Path| repo.is_some_and(|repo| repo.contains(path));
    let (home, existing) = data_folder()?;
    if inside(&existing) {
        return Err(say!(
            "Use a database outside the repository",
            "Usa una base externa al repositorio"
        )
        .into());
    }
    if init {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&home)?;
    }
    let base = home.canonicalize()?;
    if inside(&base) {
        return Err(say!(
            "Use a database outside the repository",
            "Usa una base externa al repositorio"
        )
        .into());
    }
    let mut path = base.join("memphia.db");
    if let Some(name) = previous_profile()
        && !path.try_exists()?
        && base.join(format!("{name}.db")).try_exists()?
    {
        path = base.join(format!("{name}.db"));
    }
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        if let Ok(meta) = Path::new(&name).symlink_metadata()
            && !meta.is_file()
        {
            return Err(say!("Unsupported database file", "Archivo de base no admitido").into());
        }
    }
    Ok(path)
}
pub fn git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR");
    command
}
