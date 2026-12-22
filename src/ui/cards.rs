//! Game cards and small widgets.

use super::theme::*;
use super::App;
use crate::scan::Game;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2};

pub const CARD_W: f32 = 250.0;
pub const CARD_H: f32 = 232.0;

pub fn size_text(b: u64) -> String {
    match b {
        0..1024 => format!("{b} B"),
        1024..1_048_576 => format!("{:.0} KB", b as f64 / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", b as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", b as f64 / 1_073_741_824.0),
    }
}

pub fn ago(t: u64) -> String {
    let d = crate::backup::now().saturating_sub(t);
    match d {
        0..120 => "baru saja".into(),
        120..3600 => format!("{} menit lalu", d / 60),
        3600..86_400 => format!("{} jam lalu", d / 3600),
        86_400..2_592_000 => format!("{} hari lalu", d / 86_400),
        _ => format!("{} bulan lalu", d / 2_592_000),
    }
}

pub fn status(app: &App, g: &Game) -> (&'static str, Color32) {
    match app.config.backed.get(&g.name) {
        Some(s) if *s == g.signature => ("Sudah dibackup", GOOD),
        Some(_) => ("Ada perubahan", WARN),
        None => ("Belum dibackup", MUTED),
    }
}

pub fn primary(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let b = egui::Button::new(RichText::new(text).size(17.0).strong().color(Color32::WHITE))
        .fill(ACCENT)
        .corner_radius(12)
        .min_size(vec2(190.0, 44.0));
    ui.add_enabled(enabled, b).clicked()
}

pub fn panel() -> egui::Frame {
    egui::Frame::new().fill(CARD).corner_radius(16).inner_margin(18).stroke(Stroke::new(1.0, STROKE))
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.into() } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

/// One clickable game card; clicking toggles selection.
pub fn card(app: &mut App, ui: &mut egui::Ui, g: &Game) {
    let (rect, resp) = ui.allocate_exact_size(vec2(CARD_W, CARD_H), Sense::click());
    let selected = app.selected.contains(&g.name);
    if resp.clicked() && app.busy.is_none() {
        if !app.selected.remove(&g.name) {
            app.selected.insert(g.name.clone());
        }
    }
    if !ui.is_rect_visible(rect) {
        return;
    }
    let cover = g.steam_id.and_then(|id| app.cover(id));
    let p = ui.painter();
    let fill = if resp.hovered() { CARD2 } else { CARD };
    p.rect_filled(rect, 16, fill);

    let art = Rect::from_min_size(rect.min, vec2(CARD_W, 117.0));
    let top = CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 };
    match cover {
        Some(t) => {
            egui::Image::new(&t).corner_radius(top).paint_at(ui, art);
        }
        None => {
            let hue = g.name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
            let c: Color32 = egui::ecolor::Hsva::new(hue as f32 / 360.0, 0.55, 0.45, 1.0).into();
            p.rect_filled(art, top, c);
            let initials: String = g.name.split_whitespace().filter_map(|w| w.chars().find(|c| c.is_alphanumeric())).take(3).collect();
            p.text(art.center(), Align2::CENTER_CENTER, initials.to_uppercase(), FontId::proportional(40.0), Color32::WHITE);
        }
    }

    let p = ui.painter();
    let x = rect.left() + 14.0;
    p.text(pos2(x, art.bottom() + 12.0), Align2::LEFT_TOP, clip(&g.name, 28), FontId::proportional(17.0), TEXT);
    let info = format!("{} · {} file", size_text(g.size), g.files);
    p.text(pos2(x, art.bottom() + 38.0), Align2::LEFT_TOP, info, FontId::proportional(13.5), MUTED);
    p.text(pos2(x, art.bottom() + 57.0), Align2::LEFT_TOP, format!("Terakhir main {}", ago(g.modified)), FontId::proportional(13.5), MUTED);

    let (label, color) = status(app, g);
    let y = rect.bottom() - 18.0;
    if let Some(&pr) = app.progress.get(&g.name) {
        let bar = Rect::from_min_size(pos2(x, y - 4.0), vec2(CARD_W - 28.0, 8.0));
        p.rect_filled(bar, 4, STROKE);
        p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * pr, 8.0)), 4, CYAN);
    } else {
        p.circle_filled(pos2(x + 4.0, y), 4.0, color);
        p.text(pos2(x + 14.0, y), Align2::LEFT_CENTER, label, FontId::proportional(13.5), color);
    }

    let border = if selected { Stroke::new(2.5, ACCENT) } else { Stroke::new(1.0, STROKE) };
    p.rect_stroke(rect, 16, border, StrokeKind::Inside);
    if selected {
        let c = pos2(rect.right() - 20.0, rect.top() + 20.0);
        p.circle_filled(c, 13.0, ACCENT);
        p.line(vec![c + vec2(-6.0, 0.0), c + vec2(-2.0, 4.0), c + vec2(6.0, -4.0)], Stroke::new(2.5, Color32::WHITE));
    }
    let folders: Vec<String> = g.items.iter().take(6).map(|i| i.path.display().to_string()).collect();
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}\n{}", g.name, folders.join("\n")));
}
