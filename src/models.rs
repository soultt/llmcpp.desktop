//! GGUF 模型扫描、规格识别与基于硬件的推荐。
use crate::hardware::HardwareInfo;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FitLevel {
    Perfect,
    Good,
    Slow,
    TooLarge,
}

impl FitLevel {
    pub fn label(self) -> &'static str {
        match self {
            FitLevel::Perfect => "显存可完整装载",
            FitLevel::Good => "可部分卸载到 GPU",
            FitLevel::Slow => "仅 CPU 运行",
            FitLevel::TooLarge => "内存不足",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GgufModel {
    pub path: String,
    pub name: String,
    pub size_gb: f64,
    pub params_b: f64,
    pub quant: String,
    pub fit: FitLevel,
}

#[derive(Clone, Debug)]
pub struct Recommendation {
    pub title: String,
    pub model: String,
    pub desc: String,
    pub ctx: u32,
    pub threads: u32,
    pub gpu_layers: i32,
    pub fit: FitLevel,
}

const PRESETS: &[(f64, &str, &str)] = &[
    (0.9, "1.5B Q4_K_M", "极轻量，响应最快，约 1.1 GB"),
    (2.0, "3B Q4_K_M", "轻量对话首选，约 2.0 GB"),
    (4.5, "7B Q4_K_M", "主流首选，速度与质量平衡，约 4.7 GB"),
    (6.5, "8B Q5_K_M", "更高质量，约 6.5 GB"),
    (10.0, "14B Q4_K_M", "高质量，约 9 GB"),
    (20.0, "32B Q4_K_M", "旗舰级，约 19 GB"),
    (42.0, "70B Q4_K_M", "顶级质量，约 40 GB"),
];

pub fn scan_models(root: &str) -> Vec<GgufModel> {
    let mut out = Vec::new();
    if root.trim().is_empty() {
        return out;
    }
    let hw = HardwareInfo::default();
    // 用真实硬件评估适配度（扫描本身只负责枚举文件）
    let _ = &hw;
    walk(std::path::Path::new(root), 0, &mut out);
    out.sort_by(|a, b| b.size_gb.total_cmp(&a.size_gb));
    out
}

pub fn scan_models_with_hw(root: &str, hw: &HardwareInfo) -> Vec<GgufModel> {
    let mut models = scan_models(root);
    for m in &mut models {
        m.fit = classify_fit(m.size_gb, hw);
    }
    models
}

fn walk(dir: &std::path::Path, depth: usize, out: &mut Vec<GgufModel>) {
    if depth > 3 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, depth + 1, out);
            continue;
        }
        let is_gguf = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("gguf"))
            .unwrap_or(false);
        if !is_gguf {
            continue;
        }
        let size_gb = entry.metadata().map(|m| m.len() as f64 / G).unwrap_or(0.0);
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        out.push(GgufModel {
            path: path.to_string_lossy().into_owned(),
            name,
            size_gb,
            params_b: parse_params(&path.file_name().unwrap_or_default().to_string_lossy()),
            quant: parse_quant(&path.to_string_lossy()),
            fit: FitLevel::Perfect,
        });
    }
}

const G: f64 = 1024.0 * 1024.0 * 1024.0;

fn parse_params(name: &str) -> f64 {
    let lower = name.to_lowercase();
    if lower.contains("8x22b") {
        return 176.0;
    }
    if lower.contains("8x7b") {
        return 56.0;
    }
    if lower.contains("2x7b") {
        return 14.0;
    }
    let bytes = lower.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != b'b' || i == 0 {
            continue;
        }
        let mut j = i;
        while j > 0 && (bytes[j - 1].is_ascii_digit() || bytes[j - 1] == b'.') {
            j -= 1;
        }
        if j == i || j == 0 || bytes[j - 1] == b'x' {
            continue;
        }
        if let Ok(v) = lower[j..i].parse::<f64>() {
            if (0.1..=1000.0).contains(&v) {
                return v;
            }
        }
    }
    0.0
}

fn parse_quant(name: &str) -> String {
    let upper = name.to_uppercase();
    for tag in [
        "Q4_K_M", "Q4_K_S", "Q5_K_M", "Q5_K_S", "Q6_K", "Q8_0", "Q3_K_M", "Q3_K_S", "Q2_K",
        "Q4_0", "Q4_K", "Q5_K", "IQ2_XXS", "BF16", "F16", "F32",
    ] {
        if upper.contains(tag) {
            return tag.into();
        }
    }
    "未知".into()
}

fn classify_fit(size_gb: f64, hw: &HardwareInfo) -> FitLevel {
    if size_gb <= 0.0 {
        return FitLevel::Perfect;
    }
    let vram = hw.max_vram_gb();
    let ram = hw.ram_total_gb;
    if vram >= size_gb * 1.15 {
        FitLevel::Perfect
    } else if vram > 0.5 && vram + ram * 0.75 >= size_gb * 1.15 {
        FitLevel::Good
    } else if ram >= size_gb * 1.25 {
        FitLevel::Slow
    } else {
        FitLevel::TooLarge
    }
}

pub fn suggest_threads(hw: &HardwareInfo) -> u32 {
    let n = if hw.physical_cores > 0 {
        hw.physical_cores
    } else {
        hw.logical_cores.saturating_sub(2).max(2)
    };
    n.clamp(2, 64) as u32
}

pub fn suggest_gpu_layers(model_size_gb: f64, hw: &HardwareInfo) -> i32 {
    let vram = hw.max_vram_gb();
    if vram <= 0.5 || model_size_gb <= 0.0 {
        return 0;
    }
    if vram >= model_size_gb * 1.2 {
        99
    } else {
        ((vram / model_size_gb) * 99.0 * 0.85).max(1.0) as i32
    }
}

pub fn recommendations(hw: &HardwareInfo) -> Vec<Recommendation> {
    let vram = hw.max_vram_gb();
    let budget = if vram > 1.0 { vram } else { hw.ram_total_gb * 0.55 };
    let mut best = 0usize;
    for (i, preset) in PRESETS.iter().enumerate() {
        if preset.0 <= budget {
            best = i;
        }
    }
    // 内存充足时允许再上一档（通过 CPU 分担）
    if hw.ram_total_gb >= PRESETS[best].0 * 2.2 && best + 1 < PRESETS.len() {
        best += 1;
    }

    let ctx = if hw.ram_total_gb >= 32.0 { 8192 } else { 4096 };
    let threads = suggest_threads(hw);
    let mut recs = Vec::new();
    for (idx, title) in [(best.saturating_sub(1), "极速"), (best, "均衡（推荐）"), ((best + 1).min(PRESETS.len() - 1), "高质量")] {
        let (size, model, base_desc) = PRESETS[idx];
        let layers = suggest_gpu_layers(size, hw);
        let mut desc = base_desc.to_string();
        if layers == 0 {
            desc.push_str("；当前无可用显存，将使用 CPU 推理");
        } else if layers < 99 {
            desc.push_str(&format!("；预计可卸载 {} 层到 GPU", layers));
        }
        recs.push(Recommendation {
            title: if title == "高质量" && idx == best { "均衡（推荐）".into() } else { title.into() },
            model: model.into(),
            desc,
            ctx,
            threads,
            gpu_layers: layers,
            fit: classify_fit(size, hw),
        });
    }
    recs
}
