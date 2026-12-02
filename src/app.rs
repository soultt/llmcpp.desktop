//! egui 主界面（现代浅色卡片风格）。
use crate::config::{self, AppConfig};
use crate::hardware::{self, HardwareInfo};
use crate::models::{self, FitLevel, GgufModel, Recommendation};
use crate::server::{self, ServerProcess, ServerStatus};
use crate::ui_kit::*;
use eframe::egui::{
    self, Align, Color32, Context, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea,
    Stroke, Ui, Vec2,
};
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    User,
    Assistant,
    System,
}

struct ChatMessage {
    role: Role,
    text: String,
    time: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Chat,
    Hardware,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoticeKind {
    Error,
    Warn,
    Info,
}

pub struct LlmCppApp {
    cfg: AppConfig,
    hw: HardwareInfo,
    models: Vec<GgufModel>,
    recs: Vec<Recommendation>,
    server: Option<ServerProcess>,
    chat: Vec<ChatMessage>,
    input: String,
    busy: bool,
    chat_tx: mpsc::Sender<Result<String, String>>,
    chat_rx: mpsc::Receiver<Result<String, String>>,
    notice: Option<(String, NoticeKind)>,
    tab: Tab,
    show_log: bool,
    scroll_bottom: bool,
    last_cfg: String,
}

impl LlmCppApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let cfg = config::load();
        let hw = hardware::detect();
        let recs = models::recommendations(&hw);
        let models = models::scan_models_with_hw(&cfg.model_dir, &hw);
        let last_cfg = serde_json::to_string(&cfg).unwrap_or_default();
        let (chat_tx, chat_rx) = mpsc::channel();
        #[allow(unused_mut)]
        let mut chat: Vec<ChatMessage> = Vec::new();
        #[cfg(debug_assertions)]
        if std::env::var_os("LLMCPP_DEMO_CHAT").is_some() {
            chat.push(ChatMessage {
                role: Role::User,
                text: "你好，请用中文介绍一下你自己。".into(),
                time: "10:30".into(),
            });
            chat.push(ChatMessage {
                role: Role::Assistant,
                text: "你好！我是一个运行在本地的 AI 助手，由 llama.cpp 驱动。所有对话都在你的电脑上完成，不会上传到网络。你可以问我问题，我会尽力用中文简洁地回答。".into(),
                time: "10:30".into(),
            });
        }
        Self {
            cfg,
            hw,
            models,
            recs,
            server: None,
            chat,
            input: String::new(),
            busy: false,
            chat_tx,
            chat_rx,
            notice: None,
            tab: Tab::Chat,
            show_log: false,
            scroll_bottom: false,
            last_cfg,
        }
    }

    fn status(&self) -> ServerStatus {
        self.server.as_ref().map(|s| s.status).unwrap_or(ServerStatus::Stopped)
    }

    fn running(&self) -> bool {
        matches!(self.status(), ServerStatus::Starting | ServerStatus::Ready)
    }

    fn notify(&mut self, msg: impl Into<String>, kind: NoticeKind) {
        self.notice = Some((msg.into(), kind));
    }

    fn notify_warn(&mut self, msg: impl Into<String>) {
        self.notify(msg, NoticeKind::Warn);
    }

    fn refresh_hardware(&mut self) {
        self.hw = hardware::detect();
        self.recs = models::recommendations(&self.hw);
        self.models = models::scan_models_with_hw(&self.cfg.model_dir, &self.hw);
        self.notify("硬件信息已刷新", NoticeKind::Info);
    }

    fn scan_models(&mut self) {
        self.models = models::scan_models_with_hw(&self.cfg.model_dir, &self.hw);
        if !self.models.iter().any(|m| m.path == self.cfg.selected_model) {
            self.cfg.selected_model.clear();
        }
        if self.models.is_empty() {
            self.notify_warn("未找到 GGUF 模型：请在「设置」中选择模型目录，并将 .gguf 文件放入该目录（支持子目录）");
        } else {
            self.notify(format!("找到 {} 个 GGUF 模型", self.models.len()), NoticeKind::Info);
        }
    }

    fn start_or_stop(&mut self, ctx: &Context) {
        if self.running() {
            if let Some(server) = self.server.as_mut() {
                server.stop();
            }
            self.notify("服务已停止", NoticeKind::Info);
            ctx.request_repaint();
            return;
        }
        if self.cfg.exe_path.trim().is_empty() || !std::path::Path::new(&self.cfg.exe_path).is_file() {
            self.tab = Tab::Settings;
            self.notify("请先选择有效的 llama-server.exe 路径", NoticeKind::Error);
            return;
        }
        if self.cfg.selected_model.trim().is_empty() || !std::path::Path::new(&self.cfg.selected_model).is_file() {
            self.tab = Tab::Hardware;
            self.notify("请先选择要运行的 GGUF 模型", NoticeKind::Error);
            return;
        }
        let launch = server::LaunchConfig {
            exe_path: self.cfg.exe_path.clone(),
            model_path: self.cfg.selected_model.clone(),
            host: self.cfg.host.clone(),
            port: self.cfg.port,
            ctx: self.cfg.context_size,
            threads: self.cfg.threads,
            gpu_layers: self.cfg.gpu_layers,
            flash_attn: self.cfg.flash_attn,
            extra_args: self.cfg.extra_args.clone(),
            model_name: self.cfg.model_name.clone(),
            mmproj_path: self.cfg.mmproj_path.clone(),
        };
        match ServerProcess::start(&launch) {
            Ok(process) => {
                self.server = Some(process);
                self.show_log = true;
                self.notify("正在启动 llama-server，请等待状态变为「就绪」", NoticeKind::Info);
            }
            Err(e) => self.notify(e, NoticeKind::Error),
        }
        ctx.request_repaint();
    }

    fn apply_recommendation(&mut self, rec: &Recommendation) {
        self.cfg.context_size = rec.ctx;
        self.cfg.threads = rec.threads;
        self.cfg.gpu_layers = rec.gpu_layers;
        self.notify(
            format!("已应用推荐：{}，GPU 层数 {}", rec.model, rec.gpu_layers),
            NoticeKind::Info,
        );
    }

    /// 按选中模型的实际体积与当前硬件，自动设置 GPU 层数、上下文与线程数。
    fn adapt_to_model(&mut self, model: &GgufModel) {
        let layers = models::suggest_gpu_layers(model.size_gb, &self.hw);
        let ctx = if self.hw.ram_total_gb >= 32.0 { 8192 } else { 4096 };
        let threads = models::suggest_threads(&self.hw);
        self.cfg.gpu_layers = layers;
        self.cfg.context_size = ctx;
        self.cfg.threads = threads;

        if model.fit == FitLevel::TooLarge {
            self.notify(
                format!(
                    "已选择 {}，但内存/显存可能不足；仍已应用：GPU {} 层 / 上下文 {} / 线程 {}",
                    model.name, layers, ctx, threads
                ),
                NoticeKind::Warn,
            );
        } else {
            self.notify(
                format!(
                    "已按模型 {:.1} GB 自动适配：GPU {} 层 / 上下文 {} / 线程 {}（{}）",
                    model.size_gb, layers, ctx, threads, model.fit.label()
                ),
                NoticeKind::Info,
            );
        }
    }

    fn send(&mut self, ctx: &Context) {
        let text = self.input.trim().to_string();
        if text.is_empty() || self.busy {
            return;
        }
        if !matches!(self.status(), ServerStatus::Ready) {
            self.notify("服务未就绪，请先启动并等待状态变为「就绪」", NoticeKind::Error);
            return;
        }
        let time = chrono::Local::now().format("%H:%M").to_string();
        self.chat.push(ChatMessage { role: Role::User, text, time });
        self.input.clear();
        self.busy = true;
        self.scroll_bottom = true;

        let history: Vec<(String, String)> = self
            .chat
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| (role_key(m.role).to_string(), m.text.clone()))
            .collect();
        let host = self.cfg.host.clone();
        let port = self.cfg.port;
        let system = self.cfg.system_prompt.clone();
        let temperature = self.cfg.temperature;
        let max_tokens = self.cfg.max_tokens;
        let tx = self.chat_tx.clone();
        std::thread::spawn(move || {
            let result = server::chat_once(&host, port, &history, &system, temperature, max_tokens);
            let _ = tx.send(result);
        });
        ctx.request_repaint();
    }

    fn top_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        ui.horizontal(|ui| {
            Frame::new()
                .fill(ACCENT)
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(7, 4))
                .show(ui, |ui| {
                    ui.label(RichText::new("LL").size(13.0).strong().color(Color32::WHITE));
                });
            ui.label(RichText::new("llm.cpp 控制台").size(17.0).strong().color(TEXT));
            ui.add_space(10.0);
            let (label, fg, bg) = match self.status() {
                ServerStatus::Stopped => ("已停止", TEXT_SUB, SURFACE_ALT),
                ServerStatus::Starting => ("启动中", WARN, WARN_SOFT),
                ServerStatus::Ready => ("就绪", SUCCESS, SUCCESS_SOFT),
                ServerStatus::Error => ("异常", DANGER, DANGER_SOFT),
            };
            ui.vertical(|ui| {
                pill(ui, label, fg, bg);
            });
            ui.label(RichText::new(format!("{}:{}", self.cfg.host, self.cfg.port)).size(12.0).color(TEXT_MUTE));
            if let Some((_, kind)) = &self.notice {
                if *kind != NoticeKind::Info {
                    let (icon, color) = notice_icon_color(*kind);
                    ui.label(RichText::new(format!("{} 有提示，请查看页面顶部", icon)).size(12.0).strong().color(color));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.running() {
                    if danger(ui, "停止服务") {
                        self.start_or_stop(ctx);
                    }
                } else if primary(ui, "启动服务") {
                    self.start_or_stop(ctx);
                }
                if ghost(ui, "刷新硬件") {
                    self.refresh_hardware();
                }
                if ghost(ui, "日志") {
                    self.show_log = !self.show_log;
                }
            });
        });
    }

    fn side_panel(&mut self, ui: &mut Ui) {
        ui.add_space(2.0);
        card(ui, |ui| {
            card_title(ui, "电脑配置", None);
            ui.add_space(6.0);
            info_row(ui, "CPU", &shorten(&self.hw.cpu_name, 30));
            info_row(ui, "核心", &format!("{} 物理 / {} 逻辑", self.hw.physical_cores, self.hw.logical_cores));
            info_row(ui, "内存", &format!("{:.1} / {:.1} GB", self.hw.ram_used_gb, self.hw.ram_total_gb));
            info_row(ui, "显卡", &shorten(&self.hw.gpu_summary(), 42));
            info_row(ui, "磁盘", &format!("可用 {:.0} GB", self.hw.disk_free_gb));
        });
        ui.add_space(10.0);

        card(ui, |ui| {
            ui.horizontal(|ui| {
                card_title(ui, "模型文件", None);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if mini(ui, "刷新", true) {
                        self.scan_models();
                    }
                });
            });
            ui.add_space(6.0);
            hint(ui, if self.cfg.model_dir.is_empty() { "尚未设置模型目录" } else { &self.cfg.model_dir }, TEXT_MUTE);
            ui.add_space(6.0);
            ScrollArea::vertical().auto_shrink([false, false]).max_height(250.0).show(ui, |ui| {
                if self.models.is_empty() {
                    hint(ui, "未找到 GGUF 模型，请在设置中选择目录后刷新。", TEXT_MUTE);
                }
                for i in 0..self.models.len() {
                    let m = self.models[i].clone();
                    let selected = self.cfg.selected_model == m.path;
                    let fill = if selected { ACCENT_SOFT } else { SURFACE };
                    Frame::new()
                        .fill(fill)
                        .stroke(border())
                        .corner_radius(radius_sm())
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            let label = format!("{}\n{:.1} GB · {}", m.name, m.size_gb, quant_label(&m));
                            if ui.selectable_label(selected, label).clicked() {
                                self.cfg.selected_model = m.path.clone();
                                // 同步更新模型显示名称
                                if self.cfg.model_name.is_empty() || !self.cfg.selected_model.starts_with(&m.path) {
                                    self.cfg.model_name = m.name.clone();
                                }
                                if self.cfg.auto_adapt {
                                    self.adapt_to_model(&m);
                                } else {
                                    self.notify(format!("已选择模型：{}", m.name), NoticeKind::Info);
                                }
                            }
                            ui.horizontal(|ui| {
                                pill(ui, fit_symbol(m.fit), fit_fg(m.fit), fit_bg(m.fit));
                            });
                        });
                    ui.add_space(4.0);
                }
            });
        });
        ui.add_space(10.0);

        card(ui, |ui| {
            card_title(ui, "快速推荐", Some("一键应用参数"));
            ui.add_space(6.0);
            for i in 0..self.recs.len() {
                let rec = self.recs[i].clone();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{}  {}", rec.title, rec.model)).size(12.5).strong().color(TEXT));
                        ui.label(RichText::new(format!("上下文 {} · GPU {} 层", rec.ctx, rec.gpu_layers)).size(11.0).color(TEXT_MUTE));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if mini(ui, "应用", true) {
                            self.apply_recommendation(&rec);
                        }
                    });
                });
                if i + 1 < self.recs.len() {
                    ui.separator();
                }
            }
        });
    }

    fn banner(&mut self, ui: &mut Ui) {
        let Some((msg, kind)) = self.notice.clone() else { return; };
        let (fill, stroke_color, accent, text_color) = match kind {
            NoticeKind::Error => (DANGER, Color32::from_rgb(255, 155, 155), Color32::WHITE, Color32::WHITE),
            NoticeKind::Warn => (WARN, Color32::from_rgb(255, 228, 150), Color32::from_rgb(60, 38, 0), Color32::from_rgb(50, 32, 0)),
            NoticeKind::Info => (SUCCESS, Color32::from_rgb(140, 225, 180), Color32::WHITE, Color32::WHITE),
        };
        let (icon, title) = match kind {
            NoticeKind::Error => ("✕", "错误"),
            NoticeKind::Warn => ("⚠", "注意"),
            NoticeKind::Info => ("✓", "提示"),
        };
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.5, stroke_color))
            .corner_radius(radius())
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon).size(20.0).strong().color(accent));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(title).size(14.0).strong().color(accent));
                        ui.label(RichText::new(&msg).size(13.0).color(text_color));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost(ui, "关闭") {
                            self.notice = None;
                        }
                    });
                });
            });
        ui.add_space(10.0);
    }

    fn tab_bar(&mut self, ui: &mut Ui) {
        Frame::new()
            .fill(SURFACE_ALT)
            .corner_radius(radius_sm())
            .inner_margin(Margin::symmetric(4, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (tab, label, icon) in [
                        (Tab::Chat, "对话", "◇"),
                        (Tab::Hardware, "硬件与推荐", "▣"),
                        (Tab::Settings, "设置", "⚙"),
                    ] {
                        let selected = self.tab == tab;
                        let button = egui::Button::new(
                            RichText::new(format!("{}  {}", icon, label))
                                .size(13.0)
                                .strong()
                                .color(if selected { ACCENT_DARK } else { TEXT_SUB }),
                        )
                        .fill(if selected { SURFACE } else { Color32::TRANSPARENT })
                        .corner_radius(CornerRadius::same(6));
                        if ui.add(button).clicked() {
                            self.tab = tab;
                        }
                    }
                });
            });
        ui.add_space(12.0);
    }

    fn chat_panel(&mut self, ui: &mut Ui, ctx: &Context) {
        self.banner(ui);
        ui.horizontal(|ui| {
            ui.label(RichText::new("对话").size(18.0).strong().color(TEXT));
            if self.busy {
                pill(ui, "生成中…", ACCENT, ACCENT_SOFT);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost(ui, "清空会话") {
                    self.chat.clear();
                }
            });
        });
        ui.add_space(8.0);

        let available = ui.available_size();
        Frame::new()
            .fill(SURFACE)
            .stroke(border())
            .corner_radius(radius())
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(self.scroll_bottom)
                    .max_height((available.y - 170.0).max(140.0))
                    .show(ui, |ui| {
                        if self.chat.is_empty() {
                            ui.add_space(50.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("◇").size(30.0).color(TEXT_MUTE));
                                ui.add_space(6.0);
                                ui.label(RichText::new("启动服务后即可开始对话").size(14.0).color(TEXT_SUB));
                                ui.label(RichText::new("输入中文没问题，Ctrl+Enter 发送").size(12.0).color(TEXT_MUTE));
                            });
                        }
                        for msg in &self.chat {
                            self.message_bubble(ui, msg);
                        }
                    });
            });
        self.scroll_bottom = false;

        ui.add_space(10.0);
        let can_send = matches!(self.status(), ServerStatus::Ready) && !self.busy;
        Frame::new()
            .fill(SURFACE)
            .stroke(border())
            .corner_radius(radius())
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                let editor = egui::TextEdit::multiline(&mut self.input)
                    .desired_rows(3)
                    .hint_text("输入消息…  Ctrl+Enter 发送")
                    .desired_width(ui.available_width() - 100.0);
                ui.add_enabled(can_send, editor);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Shift+Enter 换行 · 所有数据仅在本机处理").size(11.0).color(TEXT_MUTE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(can_send, egui::Button::new(
                            RichText::new("发送").size(13.0).strong().color(Color32::WHITE),
                        ).fill(ACCENT).corner_radius(radius_sm()).min_size(Vec2::new(80.0, 30.0))).clicked() {
                            self.send(ctx);
                        }
                    });
                });
            });
        if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter)) {
            self.send(ctx);
        }
    }

    fn message_bubble(&self, ui: &mut Ui, msg: &ChatMessage) {
        let (initial, avatar_color, bubble_fill, stroke, name, name_color, text_color) = match msg.role {
            Role::User => ("你", ACCENT, ACCENT_SOFT, Color32::from_rgb(190, 205, 255), "你", ACCENT_DARK, TEXT),
            Role::Assistant => ("AI", Color32::from_rgb(88, 105, 130), SURFACE, BORDER, "助手", ACCENT_DARK, TEXT),
            Role::System => ("系", WARN, WARN_SOFT, Color32::from_rgb(245, 220, 160), "系统", WARN, TEXT),
        };
        ui.horizontal(|ui| {
            Frame::new()
                .fill(avatar_color)
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(7, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new(initial).size(12.0).strong().color(Color32::WHITE));
                });
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).size(12.0).strong().color(name_color));
                    ui.label(RichText::new(&msg.time).size(10.5).color(TEXT_MUTE));
                });
                Frame::new()
                    .fill(bubble_fill)
                    .stroke(Stroke::new(1.0, stroke))
                    .corner_radius(radius_sm())
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&msg.text).size(13.5).color(text_color));
                    });
            });
        });
        ui.add_space(10.0);
    }

    fn hardware_panel(&mut self, ui: &mut Ui) {
        self.banner(ui);
        ui.label(RichText::new("电脑配置").size(18.0).strong().color(TEXT));
        ui.add_space(10.0);

        ui.columns(2, |cols| {
            stat_tile(&mut cols[0], "▣", "处理器", &shorten(&self.hw.cpu_name, 34),
                &format!("{} 物理核心 · {} MHz", self.hw.physical_cores, self.hw.cpu_mhz));
            stat_tile(&mut cols[1], "▤", "内存", &format!("{:.1} GB", self.hw.ram_total_gb),
                &format!("已使用 {:.1} GB", self.hw.ram_used_gb));
        });
        ui.add_space(8.0);
        ui.columns(2, |cols| {
            stat_tile(&mut cols[0], "◆", "显卡", &shorten(&self.hw.gpu_summary(), 34),
                &format!("显存 {:.1} / {:.1} GB", self.hw.max_vram_gb(), self.hw.total_vram_gb()));
            stat_tile(&mut cols[1], "▦", "磁盘可用", &format!("{:.0} GB", self.hw.disk_free_gb),
                &self.hw.os);
        });
        ui.add_space(14.0);

        card(ui, |ui| {
            ui.horizontal(|ui| {
                card_title(ui, "模型推荐", Some("根据硬件自动估算"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if mini(ui, "重新检测", true) {
                        self.refresh_hardware();
                    }
                });
            });
            ui.add_space(8.0);
            for i in 0..self.recs.len() {
                let rec = self.recs[i].clone();
                Frame::new()
                    .fill(CANVAS)
                    .stroke(border())
                    .corner_radius(radius_sm())
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            pill(ui, &rec.title, ACCENT_DARK, ACCENT_SOFT);
                            pill(ui, rec.fit.label(), fit_fg(rec.fit), fit_bg(rec.fit));
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new(&rec.model).size(15.0).strong().color(TEXT));
                        ui.label(RichText::new(&rec.desc).size(12.5).color(TEXT_SUB));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            pill(ui, &format!("上下文 {}", rec.ctx), TEXT_SUB, SURFACE_ALT);
                            pill(ui, &format!("线程 {}", rec.threads), TEXT_SUB, SURFACE_ALT);
                            pill(ui, &format!("GPU {} 层", rec.gpu_layers), TEXT_SUB, SURFACE_ALT);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if mini(ui, "应用此推荐", true) {
                                    self.apply_recommendation(&rec);
                                }
                            });
                        });
                    });
                ui.add_space(8.0);
            }
        });
    }

    fn settings_panel(&mut self, ui: &mut Ui) {
        self.banner(ui);
        ui.label(RichText::new("运行设置").size(18.0).strong().color(TEXT));
        ui.add_space(10.0);

        card(ui, |ui| {
            card_title(ui, "服务程序", Some("llama-server.exe"));
            ui.add_space(8.0);
            field_label(ui, "可执行文件路径");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.cfg.exe_path).desired_width(420.0));
                if ghost(ui, "浏览…") {
                    if let Some(path) = rfd::FileDialog::new().add_filter("可执行文件", &["exe"]).pick_file() {
                        self.cfg.exe_path = path.to_string_lossy().into_owned();
                    }
                }
            });
            if self.cfg.exe_path.trim().is_empty() {
                hint(ui, "✕ 尚未选择 llama-server.exe，请点击「浏览」选择", DANGER);
            } else if !std::path::Path::new(&self.cfg.exe_path).is_file() {
                hint(ui, "✕ 文件不存在，请重新选择有效的 exe 路径", DANGER);
            } else {
                hint(ui, "✓ 文件已找到", SUCCESS);
            }
        });
        ui.add_space(10.0);

        card(ui, |ui| {
            card_title(ui, "模型", Some("GGUF 文件"));
            ui.add_space(8.0);
            field_label(ui, "模型目录");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.cfg.model_dir).desired_width(420.0));
                if ghost(ui, "浏览…") {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        self.cfg.model_dir = path.to_string_lossy().into_owned();
                        self.scan_models();
                    }
                }
            });
            if self.cfg.model_dir.trim().is_empty() {
                hint(ui, "⚠ 尚未选择模型目录，无法扫描 GGUF 模型", WARN);
            } else if !std::path::Path::new(&self.cfg.model_dir).is_dir() {
                hint(ui, "✕ 目录不存在，请重新选择", DANGER);
            }
            ui.add_space(8.0);
            field_label(ui, "当前模型");
            if self.cfg.selected_model.is_empty() {
                hint(ui, "✕ 尚未选择模型，请在左侧「模型文件」中点选", DANGER);
            } else {
                ui.label(RichText::new(&model_name_from_path(&self.cfg.selected_model)).size(12.5).color(TEXT));
                if !std::path::Path::new(&self.cfg.selected_model).is_file() {
                    hint(ui, "✕ 模型文件不存在，请重新扫描并选择", DANGER);
                }
            }

            ui.add_space(10.0);
            ui.checkbox(&mut self.cfg.auto_adapt, "选择模型时自动适配运行参数");
            hint(ui, "按模型文件大小与显存/内存自动设置 GPU 层数、上下文长度和线程数", TEXT_MUTE);
        });
        ui.add_space(10.0);

        card(ui, |ui| {
            card_title(ui, "模型标识", Some("仅影响外部 API 返回的名称"));
            ui.add_space(8.0);
            field_label(ui, "模型名称（仅显示用）");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.cfg.model_name).desired_width(380.0)
                    .hint_text("留空则使用主模型文件名，如 surya-2.5-Q8_0"));
            });
            if !self.cfg.model_name.trim().is_empty() {
                hint(ui, &format!("外部请求 /v1/models 时将显示名称：{}", self.cfg.model_name.trim()), SUCCESS);
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            field_label(ui, "多模态投影模型（--mmproj）");
            let mmproj_trimmed = self.cfg.mmproj_path.trim().to_string();
            let display = if mmproj_trimmed.is_empty() {
                "未设置".to_string()
            } else {
                std::path::Path::new(&mmproj_trimmed).file_name()
                    .unwrap_or_default().to_string_lossy().to_string()
            };
            ui.horizontal(|ui| {
                let t = if display == "未设置" {
                    RichText::new(&display).color(TEXT_MUTE)
                } else {
                    RichText::new(&display).color(DANGER)
                };
                ui.label(t);
                if ui.button("浏览…").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("GGUF 模型", &["gguf"])
                        .pick_file()
                    {
                        self.cfg.mmproj_path = p.to_string_lossy().into_owned();
                    }
                }
            });
            if !mmproj_trimmed.is_empty() && !std::path::Path::new(&mmproj_trimmed).exists() {
                hint(ui, "✕ mmproj 文件不存在，请重新选择", DANGER);
            }
            hint(ui, "用于加载 CLIP 等视觉编码器，须配合主 LLM 模型使用", TEXT_MUTE);
        });
        ui.add_space(10.0);

        card(ui, |ui| {
            card_title(ui, "运行参数", None);
            ui.add_space(8.0);
            egui::Grid::new("params_grid").num_columns(2).min_col_width(118.0).max_col_width(200.0).spacing([18.0, 8.0]).show(ui, |ui| {
                field_label(ui, "监听地址");
                ui.add(egui::TextEdit::singleline(&mut self.cfg.host).desired_width(160.0));
                ui.end_row();
                field_label(ui, "端口");
                ui.add(egui::DragValue::new(&mut self.cfg.port).range(1024u16..=65535u16));
                ui.end_row();
                field_label(ui, "上下文长度");
                ui.add(egui::DragValue::new(&mut self.cfg.context_size).range(512u32..=131072u32).speed(64.0));
                ui.end_row();
                field_label(ui, "线程数");
                ui.add(egui::DragValue::new(&mut self.cfg.threads).range(1u32..=128u32));
                ui.end_row();
                field_label(ui, "GPU 层数（-1 全部）");
                ui.add(egui::DragValue::new(&mut self.cfg.gpu_layers).range(-1i32..=999i32));
                ui.end_row();
                field_label(ui, "Flash Attention");
                ui.checkbox(&mut self.cfg.flash_attn, "启用");
                ui.end_row();
            });
            ui.add_space(8.0);
            field_label(ui, "额外启动参数（空格分隔）");
            ui.add(egui::TextEdit::singleline(&mut self.cfg.extra_args).desired_width(500.0)
                .hint_text("例如：--rope-scaling yarn --rope-scale 2"));
        });
        ui.add_space(10.0);

        card(ui, |ui| {
            card_title(ui, "生成设置", None);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                field_label(ui, "温度");
                ui.add(egui::DragValue::new(&mut self.cfg.temperature).range(0.0f32..=2.0f32).speed(0.01));
                ui.add_space(16.0);
                field_label(ui, "最大 token");
                ui.add(egui::DragValue::new(&mut self.cfg.max_tokens).range(1u32..=32768u32).speed(16.0));
            });
            ui.add_space(8.0);
            field_label(ui, "系统提示词");
            ui.add(egui::TextEdit::multiline(&mut self.cfg.system_prompt).desired_rows(4).desired_width(520.0));
        });
        ui.add_space(10.0);

        card(ui, |ui| {
            card_title(ui, "保存与资源", None);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if primary(ui, "保存配置") {
                    match config::save(&self.cfg) {
                        Ok(()) => {
                            self.last_cfg = serde_json::to_string(&self.cfg).unwrap_or_default();
                            self.notify("配置已保存", NoticeKind::Info);
                        }
                        Err(e) => self.notify(format!("保存失败：{}", e), NoticeKind::Error),
                    }
                }
                if ghost(ui, "应用硬件推荐") {
                    if let Some(rec) = self.recs.get(1).or_else(|| self.recs.first()).cloned() {
                        self.apply_recommendation(&rec);
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.hyperlink_to("下载 llama.cpp", "https://github.com/ggml-org/llama.cpp/releases");
                ui.hyperlink_to("GGUF 模型库", "https://huggingface.co/models?other=gguf");
            });
            hint(ui, &format!("配置文件：{}", config::config_file().display()), TEXT_MUTE);
        });
    }

    fn log_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("服务日志").size(14.0).strong().color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost(ui, "关闭") {
                    self.show_log = false;
                }
            });
        });
        ui.add_space(6.0);
        let text = self.server.as_ref().map(|s| s.log_text()).unwrap_or_default();
        ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
            ui.label(RichText::new(if text.is_empty() { "暂无日志" } else { &text })
                .monospace().size(12.0).color(TEXT_SUB));
        });
    }
}

/// 从完整路径中提取文件名（不含目录）
fn model_name_from_path(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut s: String = text.chars().take(max).collect();
    s.push('…');
    s
}

fn info_row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.5).color(TEXT_MUTE));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(12.0).color(TEXT));
        });
    });
    ui.add_space(3.0);
}

fn quant_label(m: &GgufModel) -> String {
    let params = if m.params_b > 0.0 { format!("{:.1}B", m.params_b) } else { "?B".into() };
    format!("{} · {}", params, m.quant)
}

fn notice_icon_color(kind: NoticeKind) -> (&'static str, Color32) {
    match kind {
        NoticeKind::Error => ("✕", DANGER),
        NoticeKind::Warn => ("⚠", WARN),
        NoticeKind::Info => ("✓", SUCCESS),
    }
}

fn role_key(role: Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::System => "system",
    }
}

fn fit_symbol(fit: FitLevel) -> &'static str {
    match fit {
        FitLevel::Perfect => "显存完整装载",
        FitLevel::Good => "可部分卸载",
        FitLevel::Slow => "CPU 运行",
        FitLevel::TooLarge => "资源不足",
    }
}

fn fit_fg(fit: FitLevel) -> Color32 {
    match fit {
        FitLevel::Perfect => SUCCESS,
        FitLevel::Good => ACCENT,
        FitLevel::Slow => WARN,
        FitLevel::TooLarge => DANGER,
    }
}

fn fit_bg(fit: FitLevel) -> Color32 {
    match fit {
        FitLevel::Perfect => SUCCESS_SOFT,
        FitLevel::Good => ACCENT_SOFT,
        FitLevel::Slow => WARN_SOFT,
        FitLevel::TooLarge => DANGER_SOFT,
    }
}

impl eframe::App for LlmCppApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

        if let Some(server) = self.server.as_mut() {
            server.poll();
        }
        if let Ok(result) = self.chat_rx.try_recv() {
            self.busy = false;
            match result {
                Ok(text) => {
                    let time = chrono::Local::now().format("%H:%M").to_string();
                    self.chat.push(ChatMessage { role: Role::Assistant, text, time });
                    self.scroll_bottom = true;
                }
                Err(e) => self.notify(e, NoticeKind::Error),
            }
            ctx.request_repaint();
        }
        if let Ok(text) = serde_json::to_string(&self.cfg) {
            if text != self.last_cfg {
                if let Err(e) = config::save(&self.cfg) {
                    self.notify(format!("配置自动保存失败：{}", e), NoticeKind::Error);
                }
                self.last_cfg = text;
            }
        }

        egui::Panel::top("top_bar")
            .frame(Frame::new().fill(SURFACE).inner_margin(Margin::symmetric(16, 9)).stroke(border()))
            .show(ui, |ui| self.top_bar(ui, &ctx));
        if self.show_log {
            egui::Panel::bottom("log_panel")
                .resizable(true)
                .default_size(180.0)
                .frame(Frame::new().fill(SURFACE).inner_margin(Margin::symmetric(12, 8)).stroke(border()))
                .show(ui, |ui| self.log_panel(ui));
        }
        egui::Panel::left("side_panel")
            .resizable(true)
            .default_size(300.0)
            .min_size(250.0)
            .frame(Frame::new().fill(SURFACE).inner_margin(Margin::symmetric(14, 12)).stroke(border()))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.side_panel(ui));
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(CANVAS).inner_margin(Margin::symmetric(20, 16)))
            .show(ui, |ui| {
                self.tab_bar(ui);
                match self.tab {
                    Tab::Chat => self.chat_panel(ui, &ctx),
                    Tab::Hardware => {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.hardware_panel(ui));
                    }
                    Tab::Settings => {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.settings_panel(ui));
                    }
                }
            });
    }
}
