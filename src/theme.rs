use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Rounding, Shadow, Stroke, TextStyle, Visuals};

pub const BG_CANVAS: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0a);
pub const BG_SOFT: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
pub const BG_CARD: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1a);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);

pub const HAIRLINE: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
pub const HAIRLINE_STRONG: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);

pub const PRIMARY: Color32 = Color32::from_rgb(0x68, 0xa8, 0x88);
#[allow(dead_code)]
pub const PRIMARY_ACTIVE: Color32 = Color32::from_rgb(0x55, 0x94, 0x75);
#[allow(dead_code)]
pub const PRIMARY_DISABLED: Color32 = Color32::from_rgb(0x24, 0x38, 0x2e);
pub const ON_PRIMARY: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0a);

pub const INK: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const BODY: Color32 = Color32::from_rgb(0xcc, 0xcc, 0xcc);
pub const MUTED: Color32 = Color32::from_rgb(0x88, 0x88, 0x88);

pub const EMERALD: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
pub const ROSE: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);

pub const RADIUS_CARD: f32 = 12.0;
pub const RADIUS_CONTROL: f32 = 8.0;

pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let primary_font_path = [
        r"C:\Windows\Fonts\bahnschrift.ttf",
        r"C:\Windows\Fonts\calibrib.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).exists())
    .unwrap_or(r"C:\Windows\Fonts\segoeui.ttf");

    if let Ok(bytes) = std::fs::read(primary_font_path) {
        fonts
            .font_data
            .insert("primary_ui".to_owned(), FontData::from_owned(bytes));
        if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
            list.insert(0, "primary_ui".to_owned());
        }
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\Nirmala.ttc") {
        let mut data = FontData::from_owned(bytes);
        data.index = 1;
        fonts.font_data.insert("nirmala_ui".to_owned(), data);
        if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
            let pos = list
                .iter()
                .position(|n| n == "primary_ui")
                .map(|i| i + 1)
                .unwrap_or(0);
            list.insert(pos, "nirmala_ui".to_owned());
        }
        if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
            list.push("nirmala_ui".to_owned());
        }
    }

    let consola_path = if std::path::Path::new(r"C:\Windows\Fonts\consolab.ttf").exists() {
        r"C:\Windows\Fonts\consolab.ttf"
    } else {
        r"C:\Windows\Fonts\consola.ttf"
    };
    if let Ok(bytes) = std::fs::read(consola_path) {
        fonts
            .font_data
            .insert("consolas".to_owned(), FontData::from_owned(bytes));
        if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
            list.insert(0, "consolas".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut visuals = Visuals::dark();

    visuals.dark_mode = true;
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CARD;
    visuals.extreme_bg_color = Color32::from_rgb(0x10, 0x10, 0x10);
    visuals.faint_bg_color = BG_ELEVATED;
    visuals.code_bg_color = BG_SOFT;

    visuals.window_rounding = Rounding::same(RADIUS_CARD);
    visuals.window_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;
    visuals.menu_rounding = Rounding::same(RADIUS_CONTROL);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SOFT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, BODY);
    visuals.widgets.noninteractive.rounding = Rounding::same(RADIUS_CONTROL);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_CARD;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, INK);
    visuals.widgets.inactive.rounding = Rounding::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x2c, 0x2c, 0x2c);
    visuals.widgets.hovered.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, INK);
    visuals.widgets.hovered.rounding = Rounding::same(RADIUS_CONTROL);

    visuals.widgets.active.bg_fill = Color32::from_rgb(0x32, 0x32, 0x32);
    visuals.widgets.active.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, INK);
    visuals.widgets.active.rounding = Rounding::same(RADIUS_CONTROL);

    visuals.widgets.open.bg_fill = BG_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, INK);
    visuals.widgets.open.rounding = Rounding::same(RADIUS_CONTROL);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0x68, 0xa8, 0x88, 64);
    visuals.selection.stroke = Stroke::new(1.0_f32, PRIMARY);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.interact_size.y = 34.0;
    style.spacing.scroll.bar_width = 6.0;

    style.text_styles.insert(TextStyle::Heading, FontId::new(24.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace));

    ctx.set_style(style);
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, HAIRLINE))
        .rounding(Rounding::same(RADIUS_CARD))
        .inner_margin(egui::Margin::same(16.0))
}

pub fn soft_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_SOFT)
        .stroke(Stroke::new(1.0_f32, HAIRLINE))
        .rounding(Rounding::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::same(12.0))
}

pub fn primary_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).color(ON_PRIMARY).strong())
        .fill(PRIMARY)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(RADIUS_CONTROL))
}

pub fn danger_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).color(INK).strong())
        .fill(ROSE)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(RADIUS_CONTROL))
}

pub fn secondary_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).color(INK))
        .fill(BG_ELEVATED)
        .stroke(Stroke::new(1.0_f32, HAIRLINE))
        .rounding(Rounding::same(RADIUS_CONTROL))
}

pub fn ghost_button(label: &str, color: Color32) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).color(color))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, HAIRLINE))
        .rounding(Rounding::same(RADIUS_CONTROL))
}

pub fn pill_badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32, border: Color32) {
    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(99.0))
        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(fg).size(11.5));
        });
}
