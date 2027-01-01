use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuVendor {
    Apple,
    Nvidia,
    Amd,
    Intel,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalModelBackend {
    #[default]
    LlamaCpp,
    Mlx,
    Ollama,
}

impl LocalModelBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LlamaCpp => "llama_cpp",
            Self::Mlx => "mlx",
            Self::Ollama => "ollama",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitAssessment {
    Comfortable,
    Tight,
    TooLarge,
    #[default]
    Unknown,
}

impl FitAssessment {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Tight => "tight",
            Self::TooLarge => "too_large",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuDeviceInfo {
    pub name: String,
    #[serde(default)]
    pub vendor: GpuVendor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_bytes: Option<u64>,
    #[serde(default)]
    pub unified_memory: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalRuntimeAvailability {
    pub binary_found: bool,
    pub running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_hint: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemHardwareProfile {
    pub os: String,
    pub arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_brand: Option<String>,
    pub cpu_cores: usize,
    pub is_apple_silicon: bool,
    pub total_ram_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_ram_bytes: Option<u64>,
    pub recommended_model_memory_bytes: u64,
    #[serde(default)]
    pub gpus: Vec<GpuDeviceInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_disk_bytes: Option<u64>,
    pub llama_cpp: LocalRuntimeAvailability,
    pub mlx: LocalRuntimeAvailability,
    pub ollama: LocalRuntimeAvailability,
    pub hf_cli: LocalRuntimeAvailability,
    pub preferred_backend: LocalModelBackend,
    #[serde(default)]
    pub notes: Vec<String>,
}

pub fn assess_model_fit(
    model_bytes: u64,
    ctx_size: u64,
    memory_budget_bytes: u64,
    free_disk_bytes: Option<u64>,
) -> FitAssessment {
    if memory_budget_bytes == 0 || model_bytes == 0 {
        return FitAssessment::Unknown;
    }
    let disk_buffer = 512u64 * 1024 * 1024;
    if free_disk_bytes.is_some_and(|free| free < model_bytes.saturating_add(disk_buffer)) {
        return FitAssessment::TooLarge;
    }
    let overhead = model_bytes
        .saturating_mul(15)
        .checked_div(100)
        .unwrap_or(0)
        .saturating_add(ctx_size.saturating_mul(64 * 1024));
    let estimated = model_bytes.saturating_add(overhead);
    let max_limit = memory_budget_bytes.saturating_mul(105) / 100;
    let comfort_limit = memory_budget_bytes.saturating_mul(82) / 100;
    if estimated > max_limit {
        FitAssessment::TooLarge
    } else if estimated <= comfort_limit {
        FitAssessment::Comfortable
    } else {
        FitAssessment::Tight
    }
}
