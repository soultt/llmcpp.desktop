//! Windows 硬件信息检测：CPU / 内存 / GPU（含显存）/ 磁盘。
use serde::Serialize;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const G: f64 = 1024.0 * 1024.0 * 1024.0;

fn run_hidden(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[derive(Clone, Debug, Serialize)]
pub struct GpuInfo {
    pub name: String,
    pub vram_gb: f64,
    pub vendor: String,
    pub discrete: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct HardwareInfo {
    pub cpu_name: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub cpu_mhz: u64,
    pub ram_total_gb: f64,
    pub ram_used_gb: f64,
    pub gpus: Vec<GpuInfo>,
    pub os: String,
    pub disk_free_gb: f64,
}

impl Default for HardwareInfo {
    fn default() -> Self {
        Self {
            cpu_name: "检测中…".into(),
            physical_cores: 0,
            logical_cores: 0,
            cpu_mhz: 0,
            ram_total_gb: 0.0,
            ram_used_gb: 0.0,
            gpus: Vec::new(),
            os: String::new(),
            disk_free_gb: 0.0,
        }
    }
}

impl HardwareInfo {
    pub fn max_vram_gb(&self) -> f64 {
        self.gpus.iter().map(|g| g.vram_gb).fold(0.0, f64::max)
    }

    pub fn total_vram_gb(&self) -> f64 {
        self.gpus.iter().map(|g| g.vram_gb).sum()
    }

    pub fn gpu_summary(&self) -> String {
        if self.gpus.is_empty() {
            return "未检测到显卡".into();
        }
        self.gpus
            .iter()
            .map(|g| {
                if g.vram_gb > 0.1 {
                    format!("{} ({:.1} GB)", g.name, g.vram_gb)
                } else {
                    g.name.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

pub fn detect() -> HardwareInfo {
    let mut sys = match sysinfo::System::new() {
        Ok(s) => s,
        Err(_) => return HardwareInfo::default(),
    };
    sys.refresh_cpu_all();
    sys.refresh_memory();

    let cpu = sys.cpus().first();
    let cpu_name = cpu.map(|c| c.brand().trim().to_string()).unwrap_or_default();
    let cpu_mhz = cpu.map(|c| c.frequency()).unwrap_or(0);

    let long_os = sysinfo::System::long_os_version().unwrap_or_else(|_| "Windows".into());

    HardwareInfo {
        cpu_name,
        physical_cores: sysinfo::System::physical_core_count().unwrap_or(0),
        logical_cores: sys.cpus().len(),
        cpu_mhz,
        ram_total_gb: sys.total_memory() as f64 / G,
        ram_used_gb: sys.used_memory() as f64 / G,
        gpus: detect_gpus(),
        os: format!("{} ({})", long_os, std::env::consts::ARCH),
        disk_free_gb: detect_disk(),
    }
}

fn detect_disk() -> f64 {
    let disks = match sysinfo::Disks::new_with_refreshed_list() {
        Ok(d) => d,
        Err(_) => return 0.0,
    };
    let mut best = 0.0f64;
    for disk in disks.iter() {
        best = best.max(disk.available_space() as f64 / G);
    }
    best
}

fn detect_gpus() -> Vec<GpuInfo> {
    let mut gpus: Vec<GpuInfo> = Vec::new();

    // 1) NVIDIA 显卡：nvidia-smi 可给出准确显存
    if let Some(out) = run_hidden(
        "nvidia-smi",
        &["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"],
    ) {
        for line in out.lines() {
            let parts: Vec<&str> = line.split(',').map(str::trim).collect();
            if parts.len() < 2 || parts[0].is_empty() {
                continue;
            }
            let vram_mb = parts[1].parse::<f64>().unwrap_or(0.0);
            gpus.push(GpuInfo {
                name: parts[0].to_string(),
                vram_gb: vram_mb / 1024.0,
                vendor: "NVIDIA".into(),
                discrete: true,
            });
        }
    }

    // 2) WMI：覆盖 AMD / Intel / 无 nvidia-smi 的情况
    let ps = "Get-CimInstance Win32_VideoController | Select-Object Name,AdapterRAM | ConvertTo-Json -Compress";
    if let Some(out) = run_hidden("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", ps]) {
        let values: Vec<serde_json::Value> = match serde_json::from_str::<serde_json::Value>(&out) {
            Ok(serde_json::Value::Array(a)) => a,
            Ok(v @ serde_json::Value::Object(_)) => vec![v],
            _ => Vec::new(),
        };
        for item in values {
            let name = item["Name"].as_str().unwrap_or("").trim().to_string();
            let low = name.to_lowercase();
            if name.is_empty()
                || low.contains("microsoft")
                || low.contains("virtual")
                || low.contains("todesk")
                || low.contains("mirror")
                || low.contains("remote")
            {
                continue;
            }
            let vendor = if low.contains("nvidia") {
                "NVIDIA"
            } else if low.contains("amd") || low.contains("radeon") {
                "AMD"
            } else if low.contains("intel") {
                "Intel"
            } else {
                "其他"
            };
            // WMI 的 AdapterRAM 是 32 位，>=4GB 常被截断为约 4GB，视为未知
            let mut vram_gb = item["AdapterRAM"].as_u64().unwrap_or(0) as f64 / G;
            if (3.9..=4.1).contains(&vram_gb) {
                vram_gb = 0.0;
            }
            let discrete = vendor == "NVIDIA"
                || vendor == "AMD"
                || (vendor == "其他" && (low.contains("rtx") || low.contains("gtx") || low.contains("arc")));

            let key: String = low.chars().filter(|c| c.is_ascii_alphanumeric()).take(18).collect();
            let existing = gpus.iter().position(|g| {
                let gk: String = g.name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).take(18).collect();
                !key.is_empty() && (key.contains(&gk) || gk.contains(&key))
            });
            match existing {
                Some(i) => {
                    if gpus[i].vram_gb <= 0.1 && vram_gb > 0.1 {
                        gpus[i].vram_gb = vram_gb;
                    }
                }
                None => gpus.push(GpuInfo {
                    name,
                    vram_gb,
                    vendor: vendor.into(),
                    discrete,
                }),
            }
        }
    }

    gpus
}
