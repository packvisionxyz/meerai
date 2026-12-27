use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use meerai_core::fs_perms::create_private_dir_sync;

use crate::oauth::pkce::uuid_v4;
mod files;
use files::{write_atomic_private, write_new_private};

const HOST_ID_FILE: &str = "agent-host-id";
const HOST_ID_PREFIX: &str = "urn:uuid:";

pub fn load_or_create_host_id(data_dir: &Path) -> Result<String> {
    let path = data_dir.join(HOST_ID_FILE);
    if let Some(existing) = read_host_id(&path)? {
        return Ok(existing);
    }
    create_private_dir_sync(data_dir)
        .with_context(|| format!("failed to create {}", data_dir.display()))?;
    let host_id = format!("{HOST_ID_PREFIX}{}", uuid_v4()?);
    match write_new_private(&path, format!("{host_id}\n").as_bytes()) {
        Ok(()) => Ok(host_id),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            if let Some(existing) = read_host_id(&path)? {
                return Ok(existing);
            }
            write_atomic_private(&path, format!("{host_id}\n").as_bytes())
                .with_context(|| format!("failed to replace {}", path.display()))?;
            Ok(host_id)
        }
        Err(err) => Err(err).with_context(|| format!("failed to write {}", path.display())),
    }
}

fn read_host_id(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let trimmed = raw.trim();
            Ok(trimmed
                .starts_with(HOST_ID_PREFIX)
                .then(|| trimmed.to_string()))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("failed to read {}", path.display())),
    }
}
