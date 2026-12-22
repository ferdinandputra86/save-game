//! Step-by-step Google Drive setup, shown on the Settings page.
//! Based on Google's "Personal mode" onboarding (support.google.com/cloud/answer/15544987), checked December 2026.

use super::cards::{panel, primary};
use super::theme::*;
use super::{App, open_url};
use crate::{drive, store};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, vec2};
use std::path::{Path, PathBuf};

const PERSONAL: &str = "https://console.cloud.google.com/auth/overview/personal";
const ENABLE_DRIVE: &str = "https://console.cloud.google.com/flows/enableapi?apiid=drive.googleapis.com";
const BRANDING: &str = "https://console.developers.google.com/auth/branding";
const AUDIENCE: &str = "https://console.developers.google.com/auth/audience";
const CLIENTS: &str = "https://console.developers.google.com/auth/clients";

fn link_button(ui: &mut egui::Ui, text: &str, url: &str) {
    ui.horizontal(|ui| {
        let b = egui::Button::new(RichText::new(format!("{text}  ↗")).color(Color32::BLACK).strong()).fill(CYAN);
        if ui.add(b).on_hover_text(url).clicked() {
            open_url(url);
        }
        if ui.button("Salin link").clicked() {
            ui.ctx().copy_text(url.to_string());
        }
    });
}

/// "Do this" lines, with the words to look for on Google's page in bold.
fn line(ui: &mut egui::Ui, before: &str, bold: &str, after: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(before);
        ui.label(RichText::new(bold).strong().color(CYAN));
        ui.label(after);
    });
}

fn step(ui: &mut egui::Ui, n: u32, title: &str, done: bool, body: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
        let p = ui.painter();
        p.circle_filled(r.center(), 15.0, if done { GOOD } else { ACCENT });
        if done {
            let c = r.center();
            p.line(vec![c + vec2(-6.0, 0.0), c + vec2(-2.0, 5.0), c + vec2(7.0, -5.0)], Stroke::new(2.5, Color32::BLACK));
        } else {
            p.text(r.center(), Align2::CENTER_CENTER, n.to_string(), FontId::proportional(16.0), Color32::WHITE);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(title).size(17.0).strong());
            body(ui);
        });
    });
}

fn downloads() -> Option<PathBuf> {
    crate::paths::downloads()
}

/// Newest "client_secret*.json" in Downloads.
fn find_client(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.starts_with("client_secret") && n.ends_with(".json")
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

impl App {
    pub(super) fn drive_guide(&mut self, ui: &mut egui::Ui) {
        let idle = self.busy.is_none();
        panel().show(ui, |ui| {
            ui.set_width(ui.available_width() - 8.0);
            ui.label(RichText::new("Hubungkan Google Drive").size(19.0).strong());
            if self.connected {
                ui.label(RichText::new("Drive sudah terhubung. Backup berikutnya langsung diupload.").color(GOOD));
                if let Some((name, email)) = &self.account {
                    ui.label(format!("Masuk sebagai {name} ({email})"));
                }
                if ui.add_enabled(idle, egui::Button::new("Putuskan")).clicked() {
                    store::delete_token();
                    self.connected = false;
                    self.account = None;
                }
                return;
            }
            ui.label(RichText::new("Cukup sekali, sekitar 5 menit. Gratis. Pakai akun Google yang sama di semua langkah.").color(MUTED));
            let has_client = !self.config.client_id.is_empty();
            let before = self.config.guide;

            step(ui, 1, "Buat \"kunci\" aplikasi di Google", self.config.guide[0] || has_client, |ui| {
                link_button(ui, "Buka halaman Personal mode", PERSONAL);
                line(ui, "a. Di ", "Personal mode project", ", pilih Create a new project.");
                line(ui, "b. Di ", "Application type", ", pilih Desktop app.");
                line(ui, "c. Centang persetujuan ", "Terms of Service", ", lalu klik Continue.");
                line(ui, "d. Di jendela \"OAuth client created\", klik ", "Download JSON", ".");
                ui.label(RichText::new("Penting: JSON hanya bisa diunduh di jendela itu. Jangan ditutup sebelum diunduh.").color(WARN));
                ui.checkbox(&mut self.config.guide[0], "Sudah, file JSON sudah terunduh");
            });

            step(ui, 2, "Aktifkan Google Drive API", self.config.guide[1], |ui| {
                link_button(ui, "Aktifkan Drive API", ENABLE_DRIVE);
                line(ui, "a. Pastikan project yang terpilih ", "sama dengan langkah 1", ".");
                line(ui, "b. Klik ", "Next", " / Enable sampai muncul tanda berhasil.");
                ui.checkbox(&mut self.config.guide[1], "Sudah diaktifkan");
            });

            step(ui, 3, "Masukkan file JSON ke SaveVault", has_client, |ui| {
                ui.horizontal(|ui| {
                    if primary(ui, "Ambil dari Downloads", idle) {
                        match downloads().as_deref().and_then(find_client) {
                            Some(f) => self.use_client(&f),
                            None => self.say("Belum ada file client_secret….json di folder Downloads.", true),
                        }
                    }
                    if ui.add_enabled(idle, egui::Button::new("Pilih file sendiri")).clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                            self.use_client(&f);
                        }
                    }
                });
                if has_client {
                    ui.label(RichText::new("File sudah tersimpan.").color(GOOD));
                }
            });

            step(ui, 4, "Login Google", false, |ui| {
                line(ui, "Browser akan terbuka. Pilih akun yang tadi, lalu klik ", "Allow / Izinkan", ".");
                if primary(ui, "Hubungkan Drive", idle && has_client) {
                    self.login();
                }
                ui.label(RichText::new("SaveVault hanya bisa melihat file yang dibuatnya sendiri di Drive.").color(MUTED));
            });

            if before != self.config.guide {
                self.config.save();
            }

            ui.add_space(8.0);
            ui.collapsing("Halaman Personal mode tidak bisa dipakai?", |ui| {
                line(ui, "1. Buka Branding, klik ", "Get Started", ", isi nama aplikasi dan email, pilih External, lalu Create.");
                link_button(ui, "Buka Branding", BRANDING);
                line(ui, "2. Buka Audience, klik ", "Publish app", " sampai statusnya In production (kalau Testing, login hangus tiap 7 hari).");
                link_button(ui, "Buka Audience", AUDIENCE);
                line(ui, "3. Buka Clients, klik ", "Create Client", ", pilih Desktop app, Create, lalu unduh JSON-nya.");
                link_button(ui, "Buka Clients", CLIENTS);
                ui.label("Lalu lanjutkan dari langkah 2 di atas. Kalau muncul \"app belum diverifikasi\", klik Advanced lalu lanjutkan.");
            });
        });
    }

    fn use_client(&mut self, file: &Path) {
        let parsed = std::fs::read(file).map_err(|e| format!("Gagal membaca file: {e}")).and_then(|b| drive::parse_client(&b));
        match parsed {
            Ok((id, secret)) => {
                self.config.client_id = id;
                self.config.client_secret = secret;
                self.config.save();
                self.say("File diterima. Lanjut ke langkah 4: Hubungkan Drive.", false);
            }
            Err(e) => self.say(e, true),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn picks_only_client_secret_files() {
        let d = std::env::temp_dir().join(format!("savevault-test-guide-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("other.json"), "{}").unwrap();
        assert!(super::find_client(&d).is_none());
        std::fs::write(d.join("client_secret_123.apps.json"), "{}").unwrap();
        assert_eq!(super::find_client(&d).unwrap().file_name().unwrap(), "client_secret_123.apps.json");
        let _ = std::fs::remove_dir_all(d);
    }
}
