use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::config::AutonomyPaths;
use crate::error::{AutonomyError, Result};
use crate::state::UpgradeManifest;

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).map_err(|source| AutonomyError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    loop {
        let read = file.read(&mut buf).map_err(|source| AutonomyError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

fn copy_executable_atomic(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|source| AutonomyError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        dst.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("meerai.bin"),
        std::process::id()
    );
    let tmp = dst.with_file_name(tmp_name);
    fs::copy(src, &tmp).map_err(|source| AutonomyError::Io {
        path: tmp.clone(),
        source,
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&tmp, perms).map_err(|source| AutonomyError::Io {
            path: tmp.clone(),
            source,
        })?;
    }
    fs::rename(&tmp, dst).map_err(|source| AutonomyError::Io {
        path: dst.to_path_buf(),
        source,
    })?;
    Ok(())
}

pub fn stage_next(paths: &AutonomyPaths, built_binary: &Path) -> Result<String> {
    if !built_binary.is_file() {
        return Err(AutonomyError::Config(format!(
            "built binary not found at {}",
            built_binary.display()
        )));
    }
    let next = paths.next_bin();
    copy_executable_atomic(built_binary, &next)?;
    sha256_file(&next)
}

fn is_newer_file(candidate: &Path, existing: &Path) -> Result<bool> {
    let candidate_mtime = fs::metadata(candidate)
        .and_then(|meta| meta.modified())
        .map_err(|source| AutonomyError::Io {
            path: candidate.to_path_buf(),
            source,
        })?;
    let existing_mtime = fs::metadata(existing)
        .and_then(|meta| meta.modified())
        .map_err(|source| AutonomyError::Io {
            path: existing.to_path_buf(),
            source,
        })?;
    Ok(candidate_mtime > existing_mtime)
}

pub fn ensure_current_binary(
    paths: &AutonomyPaths,
    initial_binary: Option<&Path>,
) -> Result<PathBuf> {
    let current = paths.current_bin();
    if current.is_file() {
        if let Some(seed) = initial_binary
            && seed.is_file()
            && is_newer_file(seed, &current)?
            && sha256_file(seed)? != sha256_file(&current)?
        {
            copy_executable_atomic(seed, &current)?;
        }
        return Ok(current);
    }
    let seed = initial_binary.ok_or_else(|| {
        AutonomyError::Config(format!(
            "no active binary at {} and no --initial-bin supplied",
            current.display()
        ))
    })?;
    if !seed.is_file() {
        return Err(AutonomyError::Config(format!(
            "initial binary does not exist at {}",
            seed.display()
        )));
    }
    copy_executable_atomic(seed, &current)?;
    Ok(current)
}

pub fn swap_for_upgrade(paths: &AutonomyPaths) -> Result<()> {
    let next = paths.next_bin();
    if !next.is_file() {
        return Err(AutonomyError::NoStagedBinary);
    }
    let current = paths.current_bin();
    let prev = paths.prev_bin();
    if current.is_file() {
        if prev.exists() {
            let _ = fs::remove_file(&prev);
        }
        fs::rename(&current, &prev).map_err(|source| AutonomyError::Io {
            path: prev.clone(),
            source,
        })?;
    }
    fs::rename(&next, &current).map_err(|source| AutonomyError::Io {
        path: current,
        source,
    })?;
    Ok(())
}

pub fn rollback_to_prev(paths: &AutonomyPaths) -> Result<()> {
    let prev = paths.prev_bin();
    if !prev.is_file() {
        return Err(AutonomyError::NoRollbackBinary);
    }
    let current = paths.current_bin();
    if current.exists() {
        fs::remove_file(&current).map_err(|source| AutonomyError::Io {
            path: current.clone(),
            source,
        })?;
    }
    fs::rename(&prev, &current).map_err(|source| AutonomyError::Io {
        path: current,
        source,
    })?;
    Ok(())
}

pub fn read_log_tail(path: &Path, max_lines: usize, max_bytes: usize) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    tail_from_bytes(&bytes, max_lines, max_bytes)
}

pub fn tail_from_str(raw: &str, max_lines: usize, max_bytes: usize) -> String {
    tail_from_bytes(raw.as_bytes(), max_lines, max_bytes)
}

fn tail_from_bytes(bytes: &[u8], max_lines: usize, max_bytes: usize) -> String {
    if bytes.is_empty() || max_lines == 0 || max_bytes == 0 {
        return String::new();
    }
    let start = bytes.len().saturating_sub(max_bytes);
    let text = String::from_utf8_lossy(&bytes[start..]);
    let lines: Vec<&str> = text.lines().collect();
    let line_start = lines.len().saturating_sub(max_lines);
    lines[line_start..].join("\n")
}

pub fn write_circuit_breaker_report(
    paths: &AutonomyPaths,
    reason: &str,
    manifest: &UpgradeManifest,
    boot_tail: &str,
) -> Result<PathBuf> {
    let report_path = paths.circuit_breaker_report_path();
    if let Some(parent) = report_path.parent() {
        fs::create_dir_all(parent).map_err(|source| AutonomyError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let daily = manifest
        .daily_spend
        .as_ref()
        .map(|d| format!("{} (${:.4})", d.utc_date, d.spent_usd))
        .unwrap_or_else(|| "none".to_string());
    let staged_sha = manifest
        .staged
        .as_ref()
        .map(|s| s.target_sha.as_str())
        .unwrap_or("none");
    let body = format!(
        "# Autonomy Circuit Breaker Report\n\n\
         - **Reason:** {reason}\n\
         - **Orchestrator ID:** {}\n\
         - **Active SHA:** {}\n\
         - **Previous SHA:** {}\n\
         - **Staged SHA:** {staged_sha}\n\
         - **Consecutive Rollbacks:** {}\n\
         - **Daily Spend:** {daily}\n\n\
         ## Latest Boot Log Tail\n\n\
         ```text\n{boot_tail}\n```\n",
        manifest.orchestrator_id,
        manifest.active_sha.as_deref().unwrap_or("unknown"),
        manifest.previous_sha.as_deref().unwrap_or("none"),
        manifest.consecutive_rollbacks,
    );
    let mut file = fs::File::create(&report_path).map_err(|source| AutonomyError::Io {
        path: report_path.clone(),
        source,
    })?;
    file.write_all(body.as_bytes())
        .map_err(|source| AutonomyError::Io {
            path: report_path.clone(),
            source,
        })?;
    file.sync_all().map_err(|source| AutonomyError::Io {
        path: report_path.clone(),
        source,
    })?;
    Ok(report_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{BootOutcome, DailySpend, StagedRelease};

    #[test]
    fn manifest_roundtrip_and_staging_swap_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AutonomyPaths::new(dir.path().join("home"));

        let bin_v1 = dir.path().join("v1");
        let bin_v2 = dir.path().join("v2");
        fs::write(&bin_v1, b"binary-v1").unwrap();
        fs::write(&bin_v2, b"binary-v2").unwrap();

        let current = ensure_current_binary(&paths, Some(&bin_v1)).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"binary-v1");

        let sha_v2 = stage_next(&paths, &bin_v2).unwrap();
        assert_eq!(sha_v2.len(), 64);

        swap_for_upgrade(&paths).unwrap();
        assert_eq!(fs::read(paths.current_bin()).unwrap(), b"binary-v2");
        assert_eq!(fs::read(paths.prev_bin()).unwrap(), b"binary-v1");
        assert!(!paths.next_bin().exists());

        rollback_to_prev(&paths).unwrap();
        assert_eq!(fs::read(paths.current_bin()).unwrap(), b"binary-v1");
        assert!(!paths.prev_bin().exists());

        let manifest = UpgradeManifest {
            orchestrator_id: "orch-1".to_string(),
            active_sha: Some("sha1".to_string()),
            previous_sha: None,
            staged: Some(StagedRelease {
                target_sha: "sha2".to_string(),
                binary_sha256: sha_v2,
                staged_at_ms: 123,
                note: Some("note".to_string()),
            }),
            consecutive_rollbacks: 1,
            circuit_breaker_reason: None,
            last_boot: BootOutcome::Healthy {
                sha: Some("sha1".to_string()),
                checked_at_ms: 456,
            },
            daily_spend: Some(DailySpend {
                utc_date: "2026-12-03".to_string(),
                spent_usd: 1.25,
            }),
        };
        manifest.save_atomic(&paths.manifest_path()).unwrap();
        let reloaded =
            UpgradeManifest::load_or_default(&paths.manifest_path(), Some("orch-1")).unwrap();
        assert_eq!(manifest, reloaded);

        let report =
            write_circuit_breaker_report(&paths, "3 rollbacks", &reloaded, "panic at boot")
                .unwrap();
        let report_text = fs::read_to_string(report).unwrap();
        assert!(report_text.contains("3 rollbacks"));
        assert!(report_text.contains("panic at boot"));
    }

    #[test]
    fn log_tail_bounds_lines_and_bytes() {
        let raw = (1..=100)
            .map(|i| format!("line-{i:03}"))
            .collect::<Vec<_>>()
            .join("\n");
        let tail = tail_from_str(&raw, 5, 128);
        let lines: Vec<&str> = tail.lines().collect();
        assert_eq!(
            lines,
            vec!["line-096", "line-097", "line-098", "line-099", "line-100"]
        );
    }

    #[test]
    fn ensure_current_binary_refreshes_when_initial_binary_is_newer_and_preserves_newer_current() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AutonomyPaths::new(dir.path().join("home"));

        let bin_v1 = dir.path().join("v1");
        fs::write(&bin_v1, b"binary-v1").unwrap();
        let current = ensure_current_binary(&paths, Some(&bin_v1)).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"binary-v1");

        std::thread::sleep(std::time::Duration::from_millis(25));
        let bin_v2 = dir.path().join("v2");
        fs::write(&bin_v2, b"binary-v2").unwrap();
        let refreshed = ensure_current_binary(&paths, Some(&bin_v2)).unwrap();
        assert_eq!(fs::read(&refreshed).unwrap(), b"binary-v2");

        let preserved = ensure_current_binary(&paths, Some(&bin_v1)).unwrap();
        assert_eq!(fs::read(&preserved).unwrap(), b"binary-v2");
    }
}
