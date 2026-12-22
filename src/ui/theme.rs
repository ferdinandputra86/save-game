use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

pub const BG: Color32 = Color32::from_rgb(0x0E, 0x10, 0x18);
pub const SIDE: Color32 = Color32::from_rgb(0x13, 0x16, 0x21);
pub const CARD: Color32 = Color32::from_rgb(0x19, 0x1D, 0x2B);
pub const CARD2: Color32 = Color32::from_rgb(0x23, 0x28, 0x3A);
pub const STROKE: Color32 = Color32::from_rgb(0x2C, 0x32, 0x47);
pub const TEXT: Color32 = Color32::from_rgb(0xEB, 0xEE, 0xF7);
pub const MUTED: Color32 = Color32::from_rgb(0x94, 0x9C, 0xB3);
pub const ACCENT: Color32 = Color32::from_rgb(0x7C, 0x6C, 0xFF);
pub const CYAN: Color32 = Color32::from_rgb(0x22, 0xD3, 0xEE);
pub const GOOD: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99);
pub const WARN: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const BAD: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

pub fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert("segoe".into(), egui::FontData::from_owned(bytes).into());
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".into());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, STROKE);
    v.window_corner_radius = CornerRadius::same(16);
    v.extreme_bg_color = CARD2;
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = CYAN;
    let w = &mut v.widgets;
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.corner_radius = CornerRadius::same(10);
        s.fg_stroke.color = TEXT;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0, STROKE);
    w.inactive.weak_bg_fill = CARD2;
    w.inactive.bg_fill = CARD2;
    w.hovered.weak_bg_fill = STROKE;
    w.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 10.0);
        s.spacing.button_padding = egui::vec2(14.0, 8.0);
        s.spacing.icon_width = 20.0;
        let font = |n| FontId::new(n, FontFamily::Proportional);
        s.text_styles.insert(TextStyle::Body, font(15.5));
        s.text_styles.insert(TextStyle::Button, font(15.5));
        s.text_styles.insert(TextStyle::Small, font(13.0));
        s.text_styles.insert(TextStyle::Heading, font(26.0));
    });
}
