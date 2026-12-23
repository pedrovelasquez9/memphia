use crate::Result;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

pub fn read(path: &Path) -> Result<Option<String>> {
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_file() => Ok(Some(fs::read_to_string(path)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        _ => Err(say!("Unsupported settings", "Configuración no admitida").into()),
    }
}

pub fn save(path: &Path, text: &str, new: bool) -> Result<()> {
    let mut temporary =
        NamedTempFile::new_in(path.parent().ok_or(say!("Invalid path", "Ruta inválida"))?)?;
    temporary.write_all(text.as_bytes())?;
    if let Ok(metadata) = fs::metadata(path) {
        temporary
            .as_file()
            .set_permissions(metadata.permissions())?;
    }
    temporary.as_file().sync_all()?;
    if new {
        temporary.persist_noclobber(path)?;
    } else {
        temporary.persist(path)?;
    }
    Ok(())
}

pub fn json_path(path: &Path) -> Result<String> {
    let path = path
        .to_str()
        .ok_or(say!("The path is not UTF-8", "Ruta no UTF-8"))?;
    let path = if cfg!(windows) {
        path.trim_start_matches(r"\\?\").replace('\\', "/")
    } else {
        path.to_owned()
    };
    Ok(path)
}

pub fn portable(path: &Path) -> Result<String> {
    let path = json_path(path)?;
    // The clients run the program through a shell, inside double quotes.
    if path.contains(['"', '$', '\u{60}', '\n', '\r', '\\', '%']) {
        return Err(text!(
            "The clients cannot run a program in {path}. Set MEMPHIA_HOME to a folder without $ or % and run memphia setup --install",
            "Los clientes no pueden ejecutar un programa en {path}. Define MEMPHIA_HOME con una carpeta sin $ ni % y ejecuta memphia setup --install"
        )
        .into());
    }
    Ok(path)
}
