//! Sidebar, the three pages, the confirm dialog and notifications.

use super::cards::{self, CARD_W, ago, panel, primary, size_text};
use super::theme::*;
use super::{App, Page, local_root};
use crate::store::Custom;
use eframe::egui::{self, Align, Color32, Layout, RichText, Stroke, vec2};

fn muted(ui: &mut egui::Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(MUTED));
}

fn title(ui: &mut egui::Ui, t: &str, sub: &str) {
    ui.heading(RichText::new(t).strong());
    muted(ui, sub);
    ui.add_space(6.0);
}

impl App {
    pub(super) fn draw(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("nav")
            .exact_size(220.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(SIDE).inner_margin(16))
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(24)).show(ui, |ui| match self.page {
            Page::Games => self.games_page(ui),
            Page::Restore => self.restore_page(ui),
            Page::Settings => self.settings_page(ui),
        });
        self.confirm_dialog(ui.ctx());
        self.notification(ui.ctx());
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(RichText::new("SaveVault").size(24.0).strong().color(ACCENT));
        muted(ui, "Save game aman");
        ui.add_space(18.0);
        for (page, label) in [(Page::Games, "Game Saya"), (Page::Restore, "Restore"), (Page::Settings, "Pengaturan")] {
            let on = self.page == page;
            let b = egui::Button::new(RichText::new(label).size(16.5).color(if on { Color32::WHITE } else { TEXT }))
                .fill(if on { ACCENT } else { Color32::TRANSPARENT })
                .min_size(vec2(ui.available_width(), 40.0));
            if ui.add(b).clicked() && self.page != page {
                self.page = page;
                if page == Page::Restore {
                    self.load_folders();
                }
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let (text, color) = if self.connected { ("● Drive terhubung", GOOD) } else { ("● Drive belum terhubung", WARN) };
            ui.label(RichText::new(text).color(color));
            if let Some((name, email)) = &self.account {
                // bottom_up layout: added after the status, so it appears above it.
                ui.add(egui::Label::new(RichText::new(email).small().color(MUTED)).truncate());
                ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
            }
            if let Some(b) = self.busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(b).small().color(MUTED));
                });
            }
        });
    }

    fn games_page(&mut self, ui: &mut egui::Ui) {
        let total: u64 = self.games.iter().map(|g| g.size).sum();
        title(ui, "Game Saya", &format!("{} game ditemukan · {}", self.games.len(), size_text(total)));
        if !self.connected {
            panel().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Mulai dalam 3 langkah:").strong());
                    ui.label("1. Pilih game  →  2. Hubungkan Google Drive  →  3. Backup.");
                    if ui.link("Hubungkan Drive").clicked() {
                        self.page = Page::Settings;
                    }
                });
                muted(ui, "Sebelum terhubung, backup disimpan di Documents\\SaveVault.");
            });
        }
        let idle = self.busy.is_none();
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Cari game...").desired_width(240.0).margin(vec2(10.0, 8.0)));
            if ui.button("Pilih yang berubah").on_hover_text("Termasuk yang belum pernah dibackup").clicked() {
                self.selected = self.games.iter().filter(|g| cards::status(self, g).1 != GOOD).map(|g| g.name.clone()).collect();
            }
            if !self.selected.is_empty() && ui.button("Batal pilih").clicked() {
                self.selected.clear();
            }
            if ui.add_enabled(idle, egui::Button::new("Scan ulang")).clicked() {
                self.scan(false);
            }
        });
        ui.add_space(4.0);

        let needle = self.search.to_lowercase();
        let shown: Vec<_> = self.games.iter().filter(|g| g.name.to_lowercase().contains(&needle)).cloned().collect();
        let height = ui.available_height() - 62.0;
        egui::ScrollArea::vertical().max_height(height).auto_shrink(false).show(ui, |ui| {
            if shown.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    if idle {
                        ui.label("Belum ada game di sini.");
                        muted(ui, "Game tidak terdeteksi? Tambahkan foldernya di Pengaturan.");
                    } else {
                        ui.spinner();
                        muted(ui, "Scan pertama mengunduh database game, tunggu sebentar.");
                    }
                });
            }
            ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
            let columns = (((ui.available_width() + 14.0) / (CARD_W + 14.0)) as usize).max(1);
            for row in shown.chunks(columns) {
                ui.horizontal(|ui| row.iter().for_each(|g| cards::card(self, ui, g)));
            }
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let label = if self.connected { "Backup ke Drive" } else { "Backup lokal" };
            if primary(ui, label, idle && !self.selected.is_empty()) {
                self.backup_selected();
            }
            let size: u64 = self.games.iter().filter(|g| self.selected.contains(&g.name)).map(|g| g.size).sum();
            if self.selected.is_empty() {
                muted(ui, "Klik kartu game untuk memilih.");
            } else {
                muted(ui, format!("{} game dipilih · {}", self.selected.len(), size_text(size)));
            }
        });
    }

    fn restore_page(&mut self, ui: &mut egui::Ui) {
        title(ui, "Restore", "Kembalikan save dari backup. Save yang sekarang disimpan dulu, jadi aman.");
        let idle = self.busy.is_none();
        ui.horizontal(|ui| {
            let local = self.restore_local || !self.connected;
            ui.add_enabled_ui(idle, |ui| {
                if ui.add_enabled(self.connected, egui::Button::selectable(!local, "Google Drive")).clicked() {
                    self.restore_local = false;
                    self.load_folders();
                }
                if ui.add(egui::Button::selectable(local, "Di PC ini")).clicked() {
                    self.restore_local = true;
                    self.load_folders();
                }
                if ui.button("Muat ulang").clicked() {
                    self.load_folders();
                }
            });
        });
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.label(RichText::new("1. Pilih game").strong());
            egui::ScrollArea::vertical().id_salt("folders").auto_shrink(false).show(ui, |ui| {
                if self.folders.is_empty() && idle {
                    muted(ui, "Belum ada backup.");
                }
                for (name, source) in self.folders.clone() {
                    let on = self.chosen.as_ref() == Some(&name);
                    let b = egui::Button::selectable(on, name.as_str()).min_size(vec2(ui.available_width(), 38.0));
                    if ui.add_enabled(idle, b).clicked() {
                        self.load_versions(name, source);
                    }
                }
            });
            let ui = &mut cols[1];
            ui.label(RichText::new("2. Pilih versi").strong());
            egui::ScrollArea::vertical().id_salt("versions").auto_shrink(false).show(ui, |ui| {
                if self.chosen.is_none() {
                    muted(ui, "Pilih game di sebelah kiri.");
                }
                for (i, v) in self.versions.clone().into_iter().enumerate() {
                    panel().show(ui, |ui| {
                        ui.set_width(ui.available_width() - 4.0);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                let newest = if i == 0 { " · terbaru" } else { "" };
                                ui.label(RichText::new(format!("{}{newest}", ago(v.created))).strong());
                                muted(ui, format!("dari {} · {}", v.pc, size_text(v.size)));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(idle, egui::Button::new("Pulihkan")).clicked() {
                                    self.prepare_restore(v.source);
                                }
                            });
                        });
                    });
                }
            });
        });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        title(ui, "Pengaturan", "Sambungkan Drive dan atur folder yang dicari.");
        let idle = self.busy.is_none();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            self.drive_guide(ui);

            panel().show(ui, |ui| {
                ui.set_width(ui.available_width() - 8.0);
                ui.label(RichText::new("Folder manual").size(19.0).strong());
                muted(ui, "Untuk game yang tidak terdeteksi otomatis.");
                let mut remove = None;
                for (i, c) in self.config.custom.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button("Hapus").clicked() {
                            remove = Some(i);
                        }
                        ui.label(format!("{}  —  {}", c.name, c.path.display()));
                    });
                }
                if let Some(i) = remove {
                    self.config.custom.remove(i);
                    self.config.save();
                    self.scan(false);
                }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("Nama game").margin(vec2(10.0, 8.0)));
                    if ui.add_enabled(idle, egui::Button::new("Pilih folder save")).clicked() {
                        self.add_custom();
                    }
                });
            });

            panel().show(ui, |ui| {
                ui.set_width(ui.available_width() - 8.0);
                ui.label(RichText::new("Folder instalasi game").size(19.0).strong());
                muted(ui, "Untuk game yang menyimpan save di folder gamenya, misalnya D:\\Game atau SteamLibrary\\steamapps\\common.");
                let mut remove = None;
                for (i, d) in self.config.game_dirs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button("Hapus").clicked() {
                            remove = Some(i);
                        }
                        ui.label(d.display().to_string());
                    });
                }
                if let Some(i) = remove {
                    self.config.game_dirs.remove(i);
                    self.config.save();
                    self.scan(false);
                }
                if ui.add_enabled(idle, egui::Button::new("Tambah folder game")).clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        if d.parent().is_none() {
                            self.say("Pilih folder yang berisi game, bukan satu drive penuh.", true);
                        } else if !self.config.game_dirs.contains(&d) {
                            self.config.game_dirs.push(d);
                            self.config.save();
                            self.scan(false);
                        }
                    }
                }
            });

            ui.horizontal(|ui| {
                if ui.add_enabled(idle, egui::Button::new("Perbarui database game")).clicked() {
                    self.scan(true);
                }
                if ui.button("Buka folder backup lokal").clicked() {
                    let dir = local_root();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
                }
            });
            muted(ui, "Database lokasi save: Ludusavi Manifest (lisensi MIT).");
        });
    }

    fn add_custom(&mut self) {
        let Some(path) = rfd::FileDialog::new().pick_folder() else { return };
        if path.parent().is_none() {
            return self.say("Pilih folder save, bukan satu drive penuh.", true);
        }
        let mut name = self.new_name.trim().to_string();
        if name.is_empty() {
            name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        }
        self.config.custom.push(Custom { name, path });
        self.config.save();
        self.new_name.clear();
        self.scan(false);
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(plan) = &self.confirm else { return };
        let mut go = None;
        egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.heading(format!("Pulihkan {}?", plan.meta.game));
            ui.label(format!("Backup dari {} ({}). {} file akan ditulis ke:", plan.meta.pc, ago(plan.meta.created), plan.files.len()));
            for t in &plan.targets {
                muted(ui, t.display().to_string());
            }
            ui.label("File bernama sama akan ditimpa. File lain tidak dihapus. Save yang sekarang dibackup dulu.");
            ui.checkbox(&mut self.game_closed, "Gamenya sudah saya tutup");
            ui.horizontal(|ui| {
                if primary(ui, "Ya, pulihkan", self.game_closed && self.busy.is_none()) {
                    go = Some(true);
                }
                if ui.button("Batal").clicked() {
                    go = Some(false);
                }
            });
        });
        match go {
            Some(true) => {
                if let Some(p) = self.confirm.take() {
                    self.restore(p);
                }
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }

    fn notification(&mut self, ctx: &egui::Context) {
        let Some((text, error, since)) = self.toast.clone() else { return };
        // Errors stay until dismissed.
        if !error && since.elapsed().as_secs() >= 5 {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-20.0, -20.0))
            .show(ctx, |ui| {
                panel().stroke(Stroke::new(1.5, if error { BAD } else { GOOD })).show(ui, |ui| {
                    ui.set_max_width(380.0);
                    ui.label(text);
                    if error && ui.button("Tutup").clicked() {
                        self.toast = None;
                    }
                });
            });
    }
}
