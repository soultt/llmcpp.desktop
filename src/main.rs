#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod hardware;
mod models;
mod server;
mod ui_kit;

use eframe::egui;

fn main() -> eframe::Result<()> {
    if std::env::args().any(|arg| arg == "--print-hardware") {
        let hw = hardware::detect();
        println!("CPU: {} ({}P/{}L, {} MHz)", hw.cpu_name, hw.physical_cores, hw.logical_cores, hw.cpu_mhz);
        println!("OS: {}", hw.os);
        println!("RAM: {:.2} / {:.2} GB", hw.ram_used_gb, hw.ram_total_gb);
        println!("Disk free: {:.2} GB", hw.disk_free_gb);
        for gpu in &hw.gpus {
            println!("GPU: {} | {} | {:.2} GB | discrete={}", gpu.name, gpu.vendor, gpu.vram_gb, gpu.discrete);
        }
        let recs = models::recommendations(&hw);
        for rec in &recs {
            println!("REC: {} | {} | ctx={} threads={} ngl={}", rec.title, rec.model, rec.ctx, rec.threads, rec.gpu_layers);
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("llm.cpp 控制台"),
        ..Default::default()
    };
    eframe::run_native(
        "llm.cpp 控制台",
        options,
        Box::new(|cc| {
            install_chinese_font(&cc.egui_ctx);
            install_light_theme(&cc.egui_ctx);
            Ok(Box::new(app::LlmCppApp::new(cc)))
        }),
    )
}

/// 统一的浅色主题与字号系统。
fn install_light_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    let mut style = (*ctx.style_of(egui::Theme::Light)).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.selection.bg_fill = egui::Color32::from_rgb(74, 108, 247);
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::proportional(11.5),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::proportional(14.0),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::proportional(13.5),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::proportional(18.0),
    );
    ctx.set_style_of(egui::Theme::Light, style);
}

/// egui 默认字体不含中文；加载 Windows 自带的中文字体（仅支持 .ttf / .otf）。
fn install_chinese_font(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\Dengb.ttf",
        r"C:\Windows\Fonts\simfang.ttf",
        r"C:\Windows\Fonts\FZSTK.TTF",
    ];
    for path in candidates {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "chinese".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        // 放在回退列表末尾：拉丁字符仍用默认字体，中文自动回退到该字体
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.push("chinese".to_owned());
        }
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            family.push("chinese".to_owned());
        }
        ctx.set_fonts(fonts);
        return;
    }
}
