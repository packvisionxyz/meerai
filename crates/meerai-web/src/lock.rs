use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use meerai_core::env::now_millis;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const LOCK_FILE_NAME: &str = "web.lock";
const MAX_ACQUIRE_ATTEMPTS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebLockInfo {
    pub pid: u32,
    pub port: u16,
    pub started_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebLockStatus {
    pub info: WebLockInfo,
    pub alive: bool,
    pub path: PathBuf,
}

pub fn read_lock_status(lock_dir: &Path) -> Option<WebLockStatus> {
    let path = lock_dir.join(LOCK_FILE_NAME);
    let info = read_existing_lock(&path)?;
    let alive = is_process_alive(info.pid);
    Some(WebLockStatus { info, alive, path })
}

#[derive(Debug, Error)]
pub enum WebLockError {
    #[error("meerai web is already running (pid {pid}, port {port}, lock {})", path.display())]
    AlreadyRunning { pid: u32, port: u16, path: PathBuf },
    #[error("failed to acquire web lock: {0}")]
    Io(#[from] io::Error),
}

pub struct WebLock {
    path: PathBuf,
    info: WebLockInfo,
}

impl WebLock {
    pub fn acquire(lock_dir: &Path, port: u16) -> Result<Self, WebLockError> {
        fs::create_dir_all(lock_dir)?;
        let path = lock_dir.join(LOCK_FILE_NAME);
        let pid = std::process::id();

        for _ in 0..MAX_ACQUIRE_ATTEMPTS {
            let info = WebLockInfo {
                pid,
                port,
                started_at_ms: now_millis(),
            };
            match write_new_lock(&path, &info) {
                Ok(()) => return Ok(Self { path, info }),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    if let Some(existing) = read_existing_lock(&path)
                        && is_process_alive(existing.pid)
                    {
                        return Err(WebLockError::AlreadyRunning {
                            pid: existing.pid,
                            port: existing.port,
                            path,
                        });
                    }
                    match fs::remove_file(&path) {
                        Ok(()) => continue,
                        Err(remove_err) if remove_err.kind() == io::ErrorKind::NotFound => continue,
                        Err(remove_err) => return Err(WebLockError::Io(remove_err)),
                    }
                }
                Err(err) => return Err(WebLockError::Io(err)),
            }
        }

        if let Some(existing) = read_existing_lock(&path)
            && is_process_alive(existing.pid)
        {
            return Err(WebLockError::AlreadyRunning {
                pid: existing.pid,
                port: existing.port,
                path,
            });
        }
        Err(WebLockError::Io(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("unable to claim web lock {}", path.display()),
        )))
    }

    pub fn update_port(&mut self, port: u16) -> Result<(), WebLockError> {
        self.info.port = port;
        let payload = serde_json::to_vec(&self.info)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let mut file = File::create(&self.path)?;
        file.write_all(&payload)?;
        file.flush()?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn info(&self) -> &WebLockInfo {
        &self.info
    }
}

impl Drop for WebLock {
    fn drop(&mut self) {
        if let Some(existing) = read_existing_lock(&self.path)
            && existing.pid != self.info.pid
        {
            return;
        }
        let _ = fs::remove_file(&self.path);
    }
}

fn write_new_lock(path: &Path, info: &WebLockInfo) -> io::Result<()> {
    let payload =
        serde_json::to_vec(info).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(&payload)?;
    file.flush()?;
    Ok(())
}

fn read_existing_lock(path: &Path) -> Option<WebLockInfo> {
    let raw = fs::read_to_string(path).ok()?;
    if raw.trim().is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let retry = fs::read_to_string(path).ok()?;
        return serde_json::from_str(&retry).ok();
    }
    serde_json::from_str(&raw).ok()
}

fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if pid == std::process::id() {
        return true;
    }
    #[cfg(unix)]
    {
        match std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .output()
        {
            Ok(out) => {
                if out.status.success() {
                    return true;
                }
                let stderr = String::from_utf8_lossy(&out.stderr);
                stderr.contains("Operation not permitted") || stderr.contains("EPERM")
            }
            Err(_) => false,
        }
    }
    #[cfg(not(unix))]
    {
        #[cfg(windows)]
        {
            match std::process::Command::new("tasklist")
                .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
                .output()
            {
                Ok(out) if out.status.success() => {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let needle = format!(",\"{pid}\",");
                    stdout.contains(&needle)
                }
                _ => false,
            }
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acquires_updates_port_rejects_second_instance_and_drops_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let mut lock = WebLock::acquire(dir.path(), 0).unwrap();
        lock.update_port(28860).unwrap();
        assert_eq!(lock.info().port, 28860);

        let second = WebLock::acquire(dir.path(), 28861);
        assert!(matches!(
            second,
            Err(WebLockError::AlreadyRunning { port: 28860, .. })
        ));

        let path = lock.path().to_path_buf();
        drop(lock);
        assert!(!path.exists());

        let reacquired = WebLock::acquire(dir.path(), 28862).unwrap();
        assert_eq!(reacquired.info().port, 28862);
    }

    #[test]
    fn reclaims_stale_pid_lock_automatically() {
        let dir = tempfile::tempdir().unwrap();
        let stale = WebLockInfo {
            pid: 999_999_991,
            port: 28860,
            started_at_ms: 1,
        };
        fs::write(
            dir.path().join(LOCK_FILE_NAME),
            serde_json::to_vec(&stale).unwrap(),
        )
        .unwrap();

        let lock = WebLock::acquire(dir.path(), 28860).unwrap();
        assert_eq!(lock.info().pid, std::process::id());
    }
}
