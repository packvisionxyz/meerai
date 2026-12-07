use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{AutonomyError, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyPhase {
    #[default]
    Booting,
    Running,
    RestartPending,
    Draining,
    Swapping,
    RollingBack,
    Halted,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum VerifyJobState {
    #[default]
    Idle,
    Running {
        job_id: String,
        current_step: String,
        started_at_ms: u64,
    },
    Succeeded {
        job_id: String,
        target_sha: String,
        binary_sha256: String,
        finished_at_ms: u64,
    },
    Failed {
        job_id: String,
        failed_step: String,
        message: String,
        log_tail: String,
        finished_at_ms: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedRelease {
    pub target_sha: String,
    pub binary_sha256: String,
    pub staged_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum BootOutcome {
    #[default]
    None,
    Healthy {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha: Option<String>,
        checked_at_ms: u64,
    },
    RolledBack {
        failed_sha: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        restored_sha: Option<String>,
        at_ms: u64,
        log_tail: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DailySpend {
    pub utc_date: String,
    pub spent_usd: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UpgradeManifest {
    #[serde(default)]
    pub orchestrator_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staged: Option<StagedRelease>,
    #[serde(default)]
    pub consecutive_rollbacks: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circuit_breaker_reason: Option<String>,
    #[serde(default)]
    pub last_boot: BootOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_spend: Option<DailySpend>,
}

impl UpgradeManifest {
    pub fn for_orchestrator(orchestrator_id: impl Into<String>) -> Self {
        Self {
            orchestrator_id: orchestrator_id.into(),
            ..Default::default()
        }
    }

    pub fn load_or_default(path: &Path, orchestrator_id: Option<&str>) -> Result<Self> {
        let fallback_id = orchestrator_id.unwrap_or_default();
        if !path.exists() {
            return Ok(Self::for_orchestrator(fallback_id));
        }
        let raw = fs::read_to_string(path).map_err(|source| AutonomyError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if raw.trim().is_empty() {
            return Ok(Self::for_orchestrator(fallback_id));
        }
        let mut manifest: Self = serde_json::from_str(&raw)?;
        if manifest.orchestrator_id.trim().is_empty()
            && let Some(id) = orchestrator_id
        {
            manifest.orchestrator_id = id.to_string();
        }
        Ok(manifest)
    }

    pub fn save_atomic(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| AutonomyError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("upgrade.json"),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);
        {
            let mut file = fs::File::create(&tmp_path).map_err(|source| AutonomyError::Io {
                path: tmp_path.clone(),
                source,
            })?;
            file.write_all(&bytes).map_err(|source| AutonomyError::Io {
                path: tmp_path.clone(),
                source,
            })?;
            file.sync_all().map_err(|source| AutonomyError::Io {
                path: tmp_path.clone(),
                source,
            })?;
        }
        fs::rename(&tmp_path, path).map_err(|source| AutonomyError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    }
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

pub fn current_utc_date() -> String {
    utc_date_from_millis(now_millis())
}

pub fn utc_date_from_millis(ms: u64) -> String {
    let secs = i64::try_from(ms / 1_000).unwrap_or(0);
    Timestamp::from_second(secs)
        .map(|ts| ts.strftime("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| "1970-01-01".to_string())
}

pub fn utc_day_start_millis(ms: u64) -> u64 {
    const DAY_MS: u64 = 86_400_000;
    (ms / DAY_MS) * DAY_MS
}
