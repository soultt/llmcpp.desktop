//! 设计系统与可复用组件：现代浅色卡片风格。
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, Vec2};

// ---- Color tokens ----
pub const CANVAS: Color32 = Color32::from_rgb(246, 248, 252);
pub const SURFACE: Color32 = Color32::from_rgb(255, 255, 255);
pub const SURFACE_ALT: Color32 = Color32::from_rgb(238, 242, 249);
pub const BORDER: Color32 = Color32::from_rgb(221, 228, 239);
pub const TEXT: Color32 = Color32::from_rgb(28, 39, 56);
pub const TEXT_SUB: Color32 = Color32::from_rgb(94, 106, 126);
pub const TEXT_MUTE: Color32 = Color32::from_rgb(148, 158, 175);
pub const ACCENT: Color32 = Color32::from_rgb(74, 108, 247);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(52, 82, 214);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(233, 239, 255);
pub const SUCCESS: Color32 = Color32::from_rgb(34, 152, 101);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(227, 247, 237);
pub const WARN: Color32 = Color32::from_rgb(190, 132, 24);
pub const WARN_SOFT: Color32 = Color32::from_rgb(255, 246, 222);
pub const DANGER: Color32 = Color32::from_rgb(211, 67, 67);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(255, 234, 234);

pub fn radius() -> CornerRadius { CornerRadius::same(12) }
pub fn radius_sm() -> CornerRadius { CornerRadius::same(8) }
pub fn border() -> Stroke { Stroke::new(1.0, BORDER) }

/// 标准卡片容器：白底、细边框、12px 圆角、16px 内边距。
pub fn card<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) {
    card_with(ui, Margin::symmetric(16, 14), add_contents);
}

pub fn card_with<R>(ui: &mut Ui, margin: Margin, add_contents: impl FnOnce(&mut Ui) -> R) {
    Frame::new()
        .fill(SURFACE)
        .stroke(border())
        .corner_radius(radius())
        .inner_margin(margin)
        .show(ui, add_contents);
}

/// 卡片标题：左侧色条 + 标题 + 副标题。
pub fn card_title(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    ui.horizontal(|ui| {
        ui.add_space(1.0);
        ui.label(RichText::new("▌").size(15.0).color(ACCENT));
        ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
        if let Some(sub) = subtitle {
            ui.label(RichText::new(sub).size(11.0).color(TEXT_MUTE));
        }
    });
}

/// 小圆角标签（状态、规格等）。
pub fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

/// 主操作按钮。
pub fn primary(ui: &mut Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).size(13.0).strong().color(Color32::WHITE))
            .fill(ACCENT)
            .corner_radius(radius_sm())
            .min_size(Vec2::new(88.0, 30.0)),
    )
    .clicked()
}

/// 危险操作按钮。
pub fn danger(ui: &mut Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).size(13.0).strong().color(Color32::WHITE))
            .fill(DANGER)
            .corner_radius(radius_sm())
            .min_size(Vec2::new(88.0, 30.0)),
    )
    .clicked()
}

/// 次级按钮（浅灰底、深色字）。
pub fn ghost(ui: &mut Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.5).color(TEXT_SUB))
            .fill(SURFACE_ALT)
            .corner_radius(radius_sm())
            .min_size(Vec2::new(60.0, 28.0)),
    )
    .clicked()
}

/// 紧凑的小按钮（用于列表项内）。
pub fn mini(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).size(11.0).color(ACCENT))
            .fill(ACCENT_SOFT)
            .corner_radius(CornerRadius::same(5)),
    )
    .clicked()
}

/// 统计磁贴：图标 + 标签 + 主数值 + 说明。
pub fn stat_tile(ui: &mut Ui, icon: &str, label: &str, value: &str, hint: &str) {
    card_with(ui, Margin::symmetric(13, 11), |ui| {
        ui.horizontal(|ui| {
            Frame::new()
                .fill(ACCENT_SOFT)
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(7, 4))
                .show(ui, |ui| {
                    ui.label(RichText::new(icon).size(13.0).strong().color(ACCENT));
                });
            ui.label(RichText::new(label).size(11.5).color(TEXT_SUB));
        });
        ui.add_space(4.0);
        ui.label(RichText::new(value).size(16.0).strong().color(TEXT));
        if !hint.is_empty() {
            ui.label(RichText::new(hint).size(11.0).color(TEXT_MUTE));
        }
    });
}

/// 表单字段标签。
pub fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.5).strong().color(TEXT_SUB));
}

/// 帮助/校验文字。
pub fn hint(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(11.5).color(color));
}
