use std::net::ToSocketAddrs;
use std::path::Path;
use std::time::Duration;

use meerai_common::hf::HF_INSTALL_HINT;
use meerai_common::mlx::MLX_INSTALL_HINT;
use meerai_common::system_probe::{
    GpuDeviceInfo, GpuVendor, LocalModelBackend, LocalRuntimeAvailability, SystemHardwareProfile,
};

use crate::process_util::find_binary;

const TCP_PROBE_TIMEOUT: Duration = Duration::from_millis(350);

pub async fn probe_system_hardware(
    download_root: Option<&Path>,
    llama_base_url: &str,
    mlx_base_url: &str,
    ollama_base_url: &str,
) -> SystemHardwareProfile {
    let root_owned = download_root.map(Path::to_path_buf);
    let snapshot =
        tokio::task::spawn_blocking(move || collect_hardware_snapshot(root_owned.as_deref()))
            .await
            .unwrap_or_default();
    let HardwareSnapshot {
        os,
        arch,
        cpu_brand,
        cpu_cores,
        is_apple_silicon,
        total_ram_bytes,
        available_ram_bytes,
        gpus,
        free_disk_bytes,
    } = snapshot;

    let recommended_model_memory_bytes =
        compute_recommended_memory_budget(is_apple_silicon, total_ram_bytes, &gpus);

    let (llama_running, mlx_running, ollama_running) = tokio::join!(
        probe_url_tcp_reachable(llama_base_url),
        probe_url_tcp_reachable(mlx_base_url),
        probe_url_tcp_reachable(ollama_base_url),
    );

    let llama_cpp = LocalRuntimeAvailability {
        binary_found: find_binary("llama-server").is_some(),
        running: llama_running,
        base_url: Some(llama_base_url.to_string()),
        install_hint: Some("scripts/install-llama.sh".to_string()),
    };
    let mlx = LocalRuntimeAvailability {
        binary_found: find_binary("mlx-serve").is_some(),
        running: mlx_running,
        base_url: Some(mlx_base_url.to_string()),
        install_hint: Some(MLX_INSTALL_HINT.to_string()),
    };
    let ollama = LocalRuntimeAvailability {
        binary_found: find_binary("ollama").is_some(),
        running: ollama_running,
        base_url: Some(ollama_base_url.to_string()),
        install_hint: None,
    };
    let hf_cli = LocalRuntimeAvailability {
        binary_found: find_binary("hf").is_some() || find_binary("huggingface-cli").is_some(),
        running: false,
        base_url: None,
        install_hint: Some(HF_INSTALL_HINT.to_string()),
    };

    let preferred_backend = if is_apple_silicon && (mlx.binary_found || mlx.running) {
        LocalModelBackend::Mlx
    } else if llama_cpp.binary_found || llama_cpp.running {
        LocalModelBackend::LlamaCpp
    } else if ollama.binary_found || ollama.running {
        LocalModelBackend::Ollama
    } else if is_apple_silicon {
        LocalModelBackend::Mlx
    } else {
        LocalModelBackend::LlamaCpp
    };

    let mut notes = Vec::new();
    if is_apple_silicon {
        notes.push(
            "Apple Silicon unified memory detected; reserving ~30% for macOS and apps.".to_string(),
        );
    } else if gpus.iter().any(|g| g.vram_bytes.is_some()) {
        notes.push(
            "Dedicated GPU VRAM detected; model budget uses the largest GPU memory with CPU offload available."
                .to_string(),
        );
    }
    if !hf_cli.binary_found {
        notes.push(format!(
            "Hugging Face CLI not found on PATH. Install with: {HF_INSTALL_HINT}"
        ));
    }

    SystemHardwareProfile {
        os,
        arch,
        cpu_brand,
        cpu_cores,
        is_apple_silicon,
        total_ram_bytes,
        available_ram_bytes,
        recommended_model_memory_bytes,
        gpus,
        download_root: download_root.map(|p| p.display().to_string()),
        free_disk_bytes,
        llama_cpp,
        mlx,
        ollama,
        hf_cli,
        preferred_backend,
        notes,
    }
}

fn compute_recommended_memory_budget(
    is_apple_silicon: bool,
    total_ram_bytes: u64,
    gpus: &[GpuDeviceInfo],
) -> u64 {
    if is_apple_silicon {
        return total_ram_bytes.saturating_mul(70) / 100;
    }
    if let Some(max_vram) = gpus
        .iter()
        .filter(|g| !g.unified_memory)
        .filter_map(|g| g.vram_bytes)
        .max()
        && max_vram > 0
    {
        return max_vram.saturating_mul(85) / 100;
    }
    total_ram_bytes.saturating_mul(60) / 100
}

struct HardwareSnapshot {
    os: String,
    arch: String,
    cpu_brand: Option<String>,
    cpu_cores: usize,
    is_apple_silicon: bool,
    total_ram_bytes: u64,
    available_ram_bytes: Option<u64>,
    gpus: Vec<GpuDeviceInfo>,
    free_disk_bytes: Option<u64>,
}

impl Default for HardwareSnapshot {
    fn default() -> Self {
        Self {
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_brand: None,
            cpu_cores: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
            is_apple_silicon: false,
            total_ram_bytes: 0,
            available_ram_bytes: None,
            gpus: Vec::new(),
            free_disk_bytes: None,
        }
    }
}

fn collect_hardware_snapshot(download_root: Option<&Path>) -> HardwareSnapshot {
    let os = std::env::consts::OS.to_string();
    let arch = std::env::consts::ARCH.to_string();
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let is_apple_silicon = os == "macos" && arch == "aarch64";

    let (cpu_brand, total_ram_bytes, available_ram_bytes, gpus) =
        platform_hardware_info(is_apple_silicon);
    let free_disk_bytes = download_root.and_then(probe_free_disk_bytes);

    HardwareSnapshot {
        os,
        arch,
        cpu_brand,
        cpu_cores,
        is_apple_silicon,
        total_ram_bytes,
        available_ram_bytes,
        gpus,
        free_disk_bytes,
    }
}

#[cfg(target_os = "macos")]
fn platform_hardware_info(
    is_apple_silicon: bool,
) -> (Option<String>, u64, Option<u64>, Vec<GpuDeviceInfo>) {
    let total_ram = run_cmd_stdout("sysctl", &["-n", "hw.memsize"])
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let cpu_brand = run_cmd_stdout("sysctl", &["-n", "machdep.cpu.brand_string"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let available_ram = run_cmd_stdout("vm_stat", &[]).and_then(|s| parse_vm_stat_available(&s));
    let mut gpus = Vec::new();
    if is_apple_silicon && total_ram > 0 {
        gpus.push(GpuDeviceInfo {
            name: cpu_brand
                .clone()
                .unwrap_or_else(|| "Apple Silicon GPU".to_string()),
            vendor: GpuVendor::Apple,
            vram_bytes: Some(total_ram),
            unified_memory: true,
        });
    }
    (cpu_brand, total_ram, available_ram, gpus)
}

#[cfg(target_os = "linux")]
fn platform_hardware_info(
    _is_apple_silicon: bool,
) -> (Option<String>, u64, Option<u64>, Vec<GpuDeviceInfo>) {
    let meminfo = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let total_ram = parse_proc_meminfo_kb(&meminfo, "MemTotal:").unwrap_or(0) * 1024;
    let available_ram = parse_proc_meminfo_kb(&meminfo, "MemAvailable:").map(|kb| kb * 1024);
    let cpu_brand = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|raw| {
            raw.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split_once(':'))
                .map(|(_, v)| v.trim().to_string())
                .filter(|s| !s.is_empty())
        });
    let gpus = probe_nvidia_gpus();
    (cpu_brand, total_ram, available_ram, gpus)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn platform_hardware_info(
    _is_apple_silicon: bool,
) -> (Option<String>, u64, Option<u64>, Vec<GpuDeviceInfo>) {
    (None, 0, None, Vec::new())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn run_cmd_stdout(bin: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

#[cfg(target_os = "macos")]
fn parse_vm_stat_available(raw: &str) -> Option<u64> {
    let page_size = raw
        .lines()
        .next()
        .and_then(|line| {
            let marker = "page size of ";
            let start = line.find(marker)? + marker.len();
            line[start..].split_whitespace().next()?.parse::<u64>().ok()
        })
        .unwrap_or(16384);
    let mut pages = 0u64;
    let mut matched = false;
    for line in raw.lines().skip(1) {
        let lower = line.to_ascii_lowercase();
        let is_avail = lower.starts_with("pages free:")
            || lower.starts_with("pages inactive:")
            || lower.starts_with("pages speculative:");
        if is_avail
            && let Some((_, rest)) = line.split_once(':')
            && let Ok(val) = rest.trim().trim_end_matches('.').parse::<u64>()
        {
            pages = pages.saturating_add(val);
            matched = true;
        }
    }
    matched.then(|| pages.saturating_mul(page_size))
}

#[cfg(target_os = "linux")]
fn parse_proc_meminfo_kb(raw: &str, prefix: &str) -> Option<u64> {
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix(prefix) {
            return rest.split_whitespace().next()?.parse::<u64>().ok();
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn probe_nvidia_gpus() -> Vec<GpuDeviceInfo> {
    let Ok(output) = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut gpus = Vec::new();
    for line in text.lines() {
        let Some((name, mem_mb)) = line.split_once(',') else {
            continue;
        };
        let vram_bytes = mem_mb
            .trim()
            .parse::<u64>()
            .ok()
            .map(|mb| mb.saturating_mul(1024 * 1024));
        gpus.push(GpuDeviceInfo {
            name: name.trim().to_string(),
            vendor: GpuVendor::Nvidia,
            vram_bytes,
            unified_memory: false,
        });
    }
    gpus
}

#[cfg(unix)]
fn probe_free_disk_bytes(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let mut current = path.to_path_buf();
    while !current.exists() {
        if !current.pop() {
            return None;
        }
    }
    let c_path = CString::new(current.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    let avail = u64::from(stat.f_bavail);
    let frsize = stat.f_frsize as u64;
    Some(avail.saturating_mul(frsize))
}

#[cfg(not(unix))]
fn probe_free_disk_bytes(_path: &Path) -> Option<u64> {
    None
}

async fn probe_url_tcp_reachable(raw_url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw_url) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let default_port = if url.scheme() == "https" { 443 } else { 80 };
    let port = url.port().unwrap_or(default_port);
    let addr_str = format!("{host}:{port}");
    let Ok(mut addrs) = addr_str.to_socket_addrs() else {
        return false;
    };
    let Some(addr) = addrs.next() else {
        return false;
    };
    tokio::time::timeout(TCP_PROBE_TIMEOUT, tokio::net::TcpStream::connect(addr))
        .await
        .is_ok_and(|res| res.is_ok())
}
