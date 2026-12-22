//! App state and background jobs. Drawing lives in pages.rs and cards.rs.

mod cards;
mod guide;
mod pages;
mod theme;

use crate::backup::{self, Plan};
use crate::drive::{self, Drive, DriveFile};
use crate::paths::Env;
use crate::scan::{self, Game};
use crate::store::{self, Config};
use crate::manifest;
use eframe::egui::{self, ColorImage, TextureHandle};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Games,
    Restore,
    Settings,
}

#[derive(Clone)]
pub enum Source {
    Drive(String),
    Local(PathBuf),
}

#[derive(Clone)]
pub struct Version {
    pub source: Source,
    pub created: u64,
    pub pc: String,
    pub size: u64,
}

pub enum Msg {
    Scanned(Vec<Game>),
    Progress(String, f32),
    BackedUp(String, String),
    Cover(u64, Option<ColorImage>),
    Folders(Vec<(String, Source)>),
    Versions(String, Vec<Version>),
    Ready(Box<Plan>),
    LoggedIn,
    Account(String, String),
    Info(String),
    Error(String),
    Done,
}

pub struct App {
    pub page: Page,
    pub config: Config,
    pub games: Vec<Game>,
    pub selected: HashSet<String>,
    pub search: String,
    pub progress: HashMap<String, f32>,
    /// What the single background job is doing, if any.
    pub busy: Option<&'static str>,
    pub connected: bool,
    /// Signed-in Google account: name and email.
    pub account: Option<(String, String)>,
    pub covers: HashMap<u64, Option<TextureHandle>>,
    pub restore_local: bool,
    pub folders: Vec<(String, Source)>,
    pub chosen: Option<String>,
    pub versions: Vec<Version>,
    pub confirm: Option<Box<Plan>>,
    pub game_closed: bool,
    pub toast: Option<(String, bool, Instant)>,
    pub new_name: String,
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    cover_tx: Sender<u64>,
}

pub fn local_root() -> PathBuf {
    Env::system(Vec::new()).root("winDocuments").map_or_else(store::data_dir, |d| d.join("SaveVault"))
}

fn cover_worker(ids: Receiver<u64>, tx: Sender<Msg>, ctx: egui::Context) {
    let dir = store::data_dir().join("covers");
    let _ = std::fs::create_dir_all(&dir);
    for id in ids {
        let path = dir.join(format!("{id}.jpg"));
        let bytes = std::fs::read(&path).ok().or_else(|| {
            let fetch = |url: &str| ureq::get(url).call().ok()?.body_mut().read_to_vec().ok();
            let b = fetch(&format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{id}/header.jpg")).or_else(|| {
                // Newer games use a hashed address; the store API knows it.
                let api = format!("https://store.steampowered.com/api/appdetails?appids={id}&filters=basic");
                let v: serde_json::Value = serde_json::from_slice(&fetch(&api)?).ok()?;
                fetch(v[id.to_string()]["data"]["header_image"].as_str()?)
            })?;
            let _ = std::fs::write(&path, &b);
            Some(b)
        });
        let img = bytes.and_then(|b| image::load_from_memory(&b).ok()).map(|i| {
            let i = i.thumbnail(460, 215).to_rgba8();
            ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i)
        });
        let _ = tx.send(Msg::Cover(id, img));
        ctx.request_repaint();
    }
}

fn open_url(url: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL);
    }
}

fn local_folders() -> Vec<(String, Source)> {
    let mut v: Vec<(String, Source)> = std::fs::read_dir(local_root())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), Source::Local(e.path())))
        .collect();
    v.sort_by_key(|f| f.0.to_lowercase());
    v
}

fn local_versions(dir: &std::path::Path) -> Vec<Version> {
    let mut v: Vec<Version> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let stem = path.file_name()?.to_str()?.strip_suffix(".zip")?;
            let (stamp, pc) = stem.split_once('_')?;
            let created = stamp.split('-').next()?.parse().ok()?;
            let pc = pc.to_string();
            Some(Version { created, pc, size: e.metadata().ok()?.len(), source: Source::Local(path) })
        })
        .collect();
    v.sort_by(|a, b| b.created.cmp(&a.created));
    v
}

fn drive_version(f: DriveFile) -> Version {
    Version {
        created: f.props.get("created").and_then(|s| s.parse().ok()).unwrap_or(0),
        pc: f.props.get("pc").cloned().unwrap_or_default(),
        size: f.size.and_then(|s| s.parse().ok()).unwrap_or(0),
        source: Source::Drive(f.id),
    }
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        theme::setup(ctx);
        let (tx, rx) = channel();
        let (cover_tx, cover_rx) = channel();
        let (t, c) = (tx.clone(), ctx.clone());
        std::thread::spawn(move || cover_worker(cover_rx, t, c));
        let mut app = Self {
            // "--pengaturan" opens straight on the setup guide.
            page: if std::env::args().any(|a| a == "--pengaturan") { Page::Settings } else { Page::Games },
            config: Config::load(),
            games: Vec::new(),
            selected: HashSet::new(),
            search: String::new(),
            progress: HashMap::new(),
            busy: None,
            connected: store::load_token().is_some(),
            account: None,
            covers: HashMap::new(),
            restore_local: false,
            folders: Vec::new(),
            chosen: None,
            versions: Vec::new(),
            confirm: None,
            game_closed: false,
            toast: None,
            new_name: String::new(),
            ctx: ctx.clone(),
            tx,
            rx,
            cover_tx,
        };
        app.scan(false);
        app.fetch_account();
        app
    }

    fn env(&self) -> Env {
        Env::system(self.config.game_dirs.clone())
    }

    /// Run one job on a thread; only one at a time.
    fn job(&mut self, label: &'static str, work: impl FnOnce(&dyn Fn(Msg)) -> Result<(), String> + Send + 'static) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(label);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let send = |m| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            if let Err(e) = work(&send) {
                send(Msg::Error(e));
            }
            send(Msg::Done);
        });
    }

    pub fn scan(&mut self, refresh: bool) {
        let env = self.env();
        let custom = self.config.custom.clone();
        self.job("Mencari save game...", move |send| {
            let db = manifest::load(&store::data_dir(), refresh);
            // Emulator, Unreal and manual folders still work without the database.
            let db = db.unwrap_or_else(|e| {
                send(Msg::Error(e));
                Vec::new()
            });
            let roots = scan::steam_roots(&env.game_dirs);
            send(Msg::Scanned(scan::scan(&db, &env, &roots, &custom)));
            Ok(())
        });
    }

    pub fn backup_selected(&mut self) {
        let games: Vec<Game> = self.games.iter().filter(|g| self.selected.contains(&g.name)).cloned().collect();
        let cloud = self.connected;
        let (id, secret) = (self.config.client_id.clone(), self.config.client_secret.clone());
        self.progress = games.iter().map(|g| (g.name.clone(), 0.0)).collect();
        self.job("Membackup...", move |send| {
            let drive = if cloud { Some(Drive::connect(&id, &secret)?) } else { None };
            let mut failed = Vec::new();
            for g in &games {
                let result = backup::make_zip(g).and_then(|zip| {
                    // A local copy always exists, even if the upload fails.
                    backup::save_local(&local_root(), &g.name, &zip)?;
                    let Some(d) = &drive else { return Ok(()) };
                    let created = backup::now();
                    let pc = backup::pc_name();
                    let mut shown = 0.0;
                    d.upload(&backup::folder_name(&g.name), &format!("{created}_{pc}.zip"), &zip, &pc, created, |p| {
                        if p - shown > 0.02 || p >= 1.0 {
                            shown = p;
                            send(Msg::Progress(g.name.clone(), p));
                        }
                    })
                });
                match result {
                    Ok(()) => send(Msg::BackedUp(g.name.clone(), g.signature.clone())),
                    Err(e) => failed.push(format!("{}: {e}", g.name)),
                }
            }
            if !failed.is_empty() {
                return Err(failed.join("\n"));
            }
            let place = if drive.is_some() { "Google Drive" } else { "folder Documents\\SaveVault" };
            send(Msg::Info(format!("{} game berhasil dibackup ke {place}.", games.len())));
            Ok(())
        });
    }

    pub fn load_folders(&mut self) {
        self.chosen = None;
        self.versions.clear();
        self.folders.clear();
        if self.restore_local || !self.connected {
            self.folders = local_folders();
            return;
        }
        let (id, secret) = (self.config.client_id.clone(), self.config.client_secret.clone());
        self.job("Membaca Google Drive...", move |send| {
            let games = Drive::connect(&id, &secret)?.games()?;
            send(Msg::Folders(games.into_iter().map(|f| (f.name, Source::Drive(f.id))).collect()));
            Ok(())
        });
    }

    pub fn load_versions(&mut self, name: String, source: Source) {
        if self.busy.is_some() {
            return;
        }
        self.chosen = Some(name.clone());
        self.versions.clear();
        match source {
            Source::Local(dir) => self.versions = local_versions(&dir),
            Source::Drive(folder) => {
                let (id, secret) = (self.config.client_id.clone(), self.config.client_secret.clone());
                self.job("Membaca daftar versi...", move |send| {
                    let mut v: Vec<Version> = Drive::connect(&id, &secret)?.versions(&folder)?.into_iter().map(drive_version).collect();
                    v.sort_by(|a, b| b.created.cmp(&a.created));
                    send(Msg::Versions(name, v));
                    Ok(())
                });
            }
        }
    }

    /// Download and validate; nothing is written until the user confirms.
    pub fn prepare_restore(&mut self, source: Source) {
        let env = self.env();
        let (id, secret) = (self.config.client_id.clone(), self.config.client_secret.clone());
        self.job("Mengambil backup...", move |send| {
            let data = match source {
                Source::Local(p) => std::fs::read(p).map_err(|e| format!("Gagal membaca backup: {e}"))?,
                Source::Drive(f) => Drive::connect(&id, &secret)?.download(&f)?,
            };
            send(Msg::Ready(Box::new(backup::plan(&data, &env)?)));
            Ok(())
        });
    }

    pub fn restore(&mut self, plan: Box<Plan>) {
        let env = self.env();
        self.job("Memulihkan save...", move |send| {
            backup::apply(&plan, &env, &store::data_dir().join("sebelum-restore"))?;
            send(Msg::Info(format!("Save {} sudah dipulihkan. Selamat bermain!", plan.meta.game)));
            Ok(())
        });
    }

    pub fn login(&mut self) {
        let (id, secret) = (self.config.client_id.clone(), self.config.client_secret.clone());
        self.job("Menunggu login di browser...", move |send| {
            drive::login(&id, &secret, open_url)?;
            send(Msg::LoggedIn);
            Ok(())
        });
    }

    /// Separate from `job` so it never blocks a scan or backup. Failing just leaves the name hidden.
    pub fn fetch_account(&self) {
        if !self.connected {
            return;
        }
        let (id, secret) = (self.config.client_id.clone(), self.config.client_secret.clone());
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            if let Ok((name, email)) = Drive::connect(&id, &secret).and_then(|d| d.account()) {
                let _ = tx.send(Msg::Account(name, email));
                ctx.request_repaint();
            }
        });
    }

    pub fn say(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some((text.into(), error, Instant::now()));
    }

    pub fn cover(&mut self, id: u64) -> Option<TextureHandle> {
        if !self.covers.contains_key(&id) {
            self.covers.insert(id, None);
            let _ = self.cover_tx.send(id);
        }
        self.covers[&id].clone()
    }

    fn poll(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Scanned(g) => {
                    self.selected.retain(|n| g.iter().any(|x| &x.name == n));
                    self.games = g;
                }
                Msg::Progress(n, p) => {
                    self.progress.insert(n, p);
                }
                Msg::BackedUp(n, sig) => {
                    self.progress.remove(&n);
                    self.selected.remove(&n);
                    self.config.backed.insert(n, sig);
                    self.config.save();
                }
                Msg::Cover(id, img) => {
                    let tex = img.map(|i| self.ctx.load_texture(format!("cover{id}"), i, Default::default()));
                    self.covers.insert(id, tex);
                }
                Msg::Folders(f) => self.folders = f,
                Msg::Versions(n, v) => {
                    if self.chosen.as_ref() == Some(&n) {
                        self.versions = v;
                    }
                }
                Msg::Ready(p) => {
                    self.game_closed = false;
                    self.confirm = Some(p);
                }
                Msg::LoggedIn => {
                    self.connected = true;
                    self.say("Google Drive terhubung!", false);
                    self.fetch_account();
                }
                Msg::Account(n, e) => {
                    if self.connected {
                        self.account = Some((n, e));
                    }
                }
                Msg::Info(s) => self.say(s, false),
                Msg::Error(s) => self.say(s, true),
                Msg::Done => {
                    self.busy = None;
                    self.progress.clear();
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        self.draw(ui);
    }
}
