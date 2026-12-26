use crate::bus::{connect, protocol};
use crate::dbus::Endpoint;
use crate::{Error, Result};
use std::path::{Path, PathBuf};

#[zbus::proxy(
    interface = "org.freedesktop.FileManager1",
    default_service = "org.freedesktop.FileManager1",
    default_path = "/org/freedesktop/FileManager1"
)]
trait FileManager {
    fn show_items(&self, uris: &[&str], startup_id: &str) -> zbus::Result<()>;
}

pub fn move_to_trash(path: &Path) -> Result<()> {
    if matches!(path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return Err(Error::NotFound(path.display().to_string()));
    }
    trash::delete(path).map_err(|e| Error::Protocol(e.to_string()))
}

/// Puts back the newest Trash item that came from each of `paths`.
pub fn restore_from_trash(paths: &[PathBuf]) -> Result<()> {
    let listed = trash::os_limited::list().map_err(|e| Error::Protocol(e.to_string()))?;
    let mut newest: Vec<trash::TrashItem> = Vec::new();
    for path in paths {
        let found = listed
            .iter()
            .filter(|item| item.original_path() == *path)
            .max_by_key(|item| item.time_deleted);
        match found {
            Some(item) => newest.push(item.clone()),
            None => return Err(Error::NotFound(path.display().to_string())),
        }
    }
    trash::os_limited::restore_all(newest).map_err(|e| Error::Protocol(e.to_string()))
}

fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            uri.push(char::from(b));
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

pub async fn show_items(endpoint: &Endpoint, path: &Path) -> Result<()> {
    show_uris(endpoint, &[file_uri(path)]).await
}

async fn show_uris(endpoint: &Endpoint, uris: &[String]) -> Result<()> {
    let uris: Vec<&str> = uris.iter().map(String::as_str).collect();
    let conn = connect(endpoint).await?;
    FileManagerProxy::new(&conn)
        .await
        .map_err(protocol)?
        .show_items(&uris, "")
        .await
        .map_err(protocol)
}

/// Reaps on a thread, so a program the app does not wait on never lingers as a zombie.
pub fn spawn_reaped(cmd: &mut std::process::Command) -> std::io::Result<u32> {
    let mut child = cmd.spawn()?;
    let pid = child.id();
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

fn open_folder(path: &Path) -> Result<()> {
    let folder = path.parent().unwrap_or(path);
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    spawn_reaped(&mut cmd)
        .map(|_| ())
        .map_err(|source| Error::Io {
            path: "xdg-open".into(),
            source,
        })
}

pub async fn show_in_file_manager(endpoint: &Endpoint, path: &Path) -> Result<()> {
    show_all_in_file_manager(endpoint, &[path.to_path_buf()]).await
}

/// Without a file manager on the bus only the first file's folder opens.
pub async fn show_all_in_file_manager(endpoint: &Endpoint, paths: &[PathBuf]) -> Result<()> {
    let Some(first) = paths.first() else {
        return Ok(());
    };
    let uris: Vec<String> = paths.iter().map(|p| file_uri(p)).collect();
    match show_uris(endpoint, &uris).await {
        Ok(()) => Ok(()),
        Err(e) => {
            tracing::debug!("FileManager1.ShowItems failed ({e}); opening the folder");
            open_folder(first)
        }
    }
}
