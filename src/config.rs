use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
    /// llama-server.exe 的完整路径
    pub exe_path: String,
    /// GGUF 模型所在目录
    pub model_dir: String,
    /// 当前选中的 GGUF 文件完整路径
    pub selected_model: String,
    pub host: String,
    pub port: u16,
    pub context_size: u32,
    pub threads: u32,
    /// -1 表示全部放入 GPU
    pub gpu_layers: i32,
    pub temperature: f32,
    pub max_tokens: u32,
    pub system_prompt: String,
    pub flash_attn: bool,
    pub extra_args: String,
    /// 模型对外显示名称（传给 llama-server --model-name），留空则用文件名
    #[serde(default)]
    pub model_name: String,
    /// 多模态投影模型路径（mmproj，如 CLIP），留空则不使用
    #[serde(default)]
    pub mmproj_path: String,
    /// 选择模型时自动按模型体积/硬件调整运行参数
    #[serde(default = "default_auto_adapt")]
    pub auto_adapt: bool,
}

fn default_auto_adapt() -> bool { true }

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            exe_path: String::new(),
            model_dir: String::new(),
            selected_model: String::new(),
            host: "127.0.0.1".into(),
            port: 8080,
            context_size: 4096,
            threads: 4,
            gpu_layers: -1,
            temperature: 0.7,
            max_tokens: 512,
            system_prompt: "你是一个有用的 AI 助手，请用中文简洁、准确地回答问题。".into(),
            flash_attn: false,
            extra_args: String::new(),
            model_name: String::new(),
            mmproj_path: String::new(),
            auto_adapt: true,
        }
    }
}

pub fn config_file() -> PathBuf {
    if let Some(dirs) = directories::ProjectDirs::from("com", "llmcpp", "llmcpp-gui") {
        dirs.config_dir().join("config.json")
    } else {
        PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into()))
            .join("llmcpp-gui")
            .join("config.json")
    }
}

pub fn load() -> AppConfig {
    let path = config_file();
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

pub fn save(cfg: &AppConfig) -> Result<()> {
    let path = config_file();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(cfg)?;
    std::fs::write(path, text).context("写入配置文件失败")
}
