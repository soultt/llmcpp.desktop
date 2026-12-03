//! llama-server 进程管理与 OpenAI 兼容 API 调用。
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerStatus {
    Stopped,
    Starting,
    Ready,
    Error,
}

#[derive(Debug)]
pub enum ServerEvent {
    Ready,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct LaunchConfig {
    pub exe_path: String,
    pub model_path: String,
    pub host: String,
    pub port: u16,
    pub ctx: u32,
    pub threads: u32,
    pub gpu_layers: i32,
    pub flash_attn: bool,
    pub extra_args: String,
    /// 传给 llama-server 的 --model-name，留空由服务器自动生成
    pub model_name: String,
    /// 多模态投影模型路径（--mmproj），留空则不使用
    pub mmproj_path: String,
}

pub struct ServerProcess {
    child: Option<Child>,
    pub status: ServerStatus,
    pub logs: Arc<Mutex<VecDeque<String>>>,
    events: mpsc::Receiver<ServerEvent>,
}

impl ServerProcess {
    pub fn start(cfg: &LaunchConfig) -> Result<Self, String> {
        let mut cmd = Command::new(&cfg.exe_path);
        cmd.arg("-m")
            .arg(&cfg.model_path)
            .arg("--host")
            .arg(&cfg.host)
            .arg("--port")
            .arg(cfg.port.to_string())
            .arg("-c")
            .arg(cfg.ctx.to_string())
            .arg("-t")
            .arg(cfg.threads.to_string())
            .arg("--threads-batch")
            .arg(cfg.threads.to_string())
            .arg("-ngl")
            .arg(cfg.gpu_layers.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // --mmproj 多模态投影模型（CLIP），可选
        if !cfg.mmproj_path.is_empty() && std::path::Path::new(&cfg.mmproj_path).exists() {
            cmd.arg("--mmproj").arg(&cfg.mmproj_path);
        }
        // --model-name 较新版本的 llama-server 才支持，先不传，由 GUI 内部清理显示名
        // --alias / -a: 设置模型别名供 API 使用（逗号分隔）
        if !cfg.model_name.is_empty() {
            cmd.arg("-a").arg(&cfg.model_name);
        }
        if cfg.flash_attn {
            cmd.arg("--flash-attn").arg("on");
        }
        for arg in cfg.extra_args.split_whitespace() {
            cmd.arg(arg);
        }
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let logs: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::with_capacity(400)));
        {
            let mut g = logs.lock().unwrap();
            let model_short = std::path::Path::new(&cfg.model_path).file_name().unwrap_or_default().to_string_lossy().into_owned();
            g.push_back(format!("[sys] 启动：{} -m {}", cfg.exe_path, model_short));
            g.push_back(format!("[sys] 监听 {}:{}，上下文 {}，线程 {}，GPU 层数 {}", cfg.host, cfg.port, cfg.ctx, cfg.threads, cfg.gpu_layers));
            
        }

        let mut child = cmd.spawn().map_err(|e| format!("无法启动 llama-server：{}", e))?;

        {
            let logs = logs.clone();
            if let Some(stream) = child.stdout.take() {
                std::thread::spawn(move || {
                    for line in BufReader::new(stream).lines() {
                        match line {
                            Ok(line) => push_log(&logs, format!("[out] {}", line)),
                            Err(_) => break,
                        }
                    }
                });
            }
        }
        {
            let logs = logs.clone();
            if let Some(stream) = child.stderr.take() {
                std::thread::spawn(move || {
                    for line in BufReader::new(stream).lines() {
                        match line {
                            Ok(line) => push_log(&logs, format!("[err] {}", line)),
                            Err(_) => break,
                        }
                    }
                });
            }
        }
        let (tx, rx) = mpsc::channel();
        let url = format!("http://{}:{}/health", cfg.host, cfg.port);
        let logs2 = logs.clone();
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(180);
            while Instant::now() < deadline {
                if ureq::get(&url).call().is_ok() {
                    push_log(&logs2, "[sys] 服务已就绪".into());
                    let _ = tx.send(ServerEvent::Ready);
                    return;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            let _ = tx.send(ServerEvent::Failed("等待服务就绪超时（180 秒），请查看日志".into()));
        });

        Ok(Self {
            child: Some(child),
            status: ServerStatus::Starting,
            logs,
            events: rx,
        })
    }

    pub fn poll(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                ServerEvent::Ready => self.status = ServerStatus::Ready,
                ServerEvent::Failed(msg) => {
                    self.status = ServerStatus::Error;
                    push_log(&self.logs, format!("[sys] {}", msg));
                }
            }
        }
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(code)) = child.try_wait() {
                push_log(&self.logs, format!("[sys] 进程退出，退出码：{}", code));
                self.status = ServerStatus::Error;
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        push_log(&self.logs, "[sys] 服务已停止".into());
        self.status = ServerStatus::Stopped;
    }

    pub fn log_text(&self) -> String {
        let lines: Vec<String> = self.logs.lock().unwrap().iter().cloned().collect();
        let skip = lines.len().saturating_sub(300);
        lines[skip..].join("\n")
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

fn push_log(logs: &Arc<Mutex<VecDeque<String>>>, line: String) {
    if let Ok(mut g) = logs.lock() {
        g.push_back(line);
        while g.len() > 400 {
            g.pop_front();
        }
    }
}

#[derive(Serialize)]
struct ApiMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    messages: Vec<ApiMessage<'a>>,
    temperature: f32,
    max_tokens: u32,
    stream: bool,
}

pub fn chat_once(
    host: &str,
    port: u16,
    history: &[(String, String)],
    system: &str,
    temperature: f32,
    max_tokens: u32,
) -> Result<String, String> {
    let mut messages = Vec::with_capacity(history.len() + 1);
    if !system.trim().is_empty() {
        messages.push(ApiMessage { role: "system", content: system });
    }
    for (role, content) in history {
        messages.push(ApiMessage { role, content });
    }
    let body = ChatRequest {
        messages,
        temperature,
        max_tokens,
        stream: false,
    };
    let url = format!("http://{}:{}/v1/chat/completions", host, port);
    let mut response = ureq::post(&url)
        .send_json(&body)
        .map_err(|e| format!("请求 llama-server 失败：{}", e))?;
    let value: serde_json::Value = response
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析响应失败：{}", e))?;
    let content = value["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    if content.is_empty() {
        Err("模型返回了空内容，请查看服务日志".into())
    } else {
        Ok(content)
    }
}

