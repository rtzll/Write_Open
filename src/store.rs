use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use crate::document::{Draft, FileDocument};

#[derive(Serialize, Deserialize)]
pub struct Session {
    pub document: FileDocument,
    pub path: Option<PathBuf>,
    pub dirty: bool,
}

pub fn session_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("WRITE_OPEN_SESSION") {
        return (!path.is_empty()).then(|| PathBuf::from(path));
    }
    rune::dirs::AppDirs::new("Write_Open").map(|dirs| dirs.state().join("Session.json"))
}

pub fn first_launch() -> bool {
    rune::dirs::AppDirs::new("Write_Open").is_some_and(|dirs| claim_first_launch(dirs.state()))
}

fn claim_first_launch(directory: &Path) -> bool {
    fs::create_dir_all(directory).is_ok()
        && OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(directory.join("launched"))
            .is_ok()
}

pub fn load_session(path: &Path) -> Result<Option<Session>, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn open(path: &Path) -> Result<(Draft, Option<PathBuf>), String> {
    let source = fs::read_to_string(path).map_err(|e| e.to_string())?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("writeopen"))
    {
        let file = serde_json::from_str(&source).map_err(|e| e.to_string())?;
        let draft = Draft::restore(file)?;
        return Ok((draft, Some(path.to_owned())));
    }
    Ok((
        Draft::new(&source.replace("\r\n", "\n").replace('\r', "\n")),
        None,
    ))
}

pub fn save(path: &Path, document: &FileDocument) -> Result<PathBuf, String> {
    let path = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("writeopen"))
    {
        path.to_owned()
    } else {
        let mut name = path
            .file_name()
            .ok_or("Choose a filename for the draft.")?
            .to_owned();
        name.push(".writeopen");
        let qualified = path.with_file_name(name);
        if qualified.exists() {
            return Err(
                "A draft with that name already exists. Choose the .writeopen file to replace it."
                    .into(),
            );
        }
        qualified
    };
    json(&path, document)?;
    Ok(path)
}

pub fn json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    write(path, &bytes).map_err(|e| e.to_string())
}

pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic(path, |file| file.write_all(bytes))
}

fn write_atomic(path: &Path, fill: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    // A previous process with the same PID may have stopped before rename.
    // Keep exclusive creation and leave any existing file untouched.
    let (temp, mut file) = loop {
        let temp = parent.join(format!(
            ".write-open-{}-{}.tmp",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed),
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)
        {
            Ok(file) => break (temp, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let result = fill(&mut file).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests;
