//! Known Windows folders and portable "<token>\rest" paths.

use std::path::{Component, Path, PathBuf};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::core::GUID;

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

#[derive(Clone)]
pub struct Env {
    /// Token name -> real folder.
    pub roots: Vec<(&'static str, PathBuf)>,
    /// Folders that contain installed games (for "<base:Name>" paths).
    pub game_dirs: Vec<PathBuf>,
}

pub fn downloads() -> Option<PathBuf> {
    known(&FOLDERID_Downloads)
}

impl Env {
    pub fn system(game_dirs: Vec<PathBuf>) -> Self {
        let table = [
            ("winLocalAppDataLow", known(&FOLDERID_LocalAppDataLow)),
            ("winLocalAppData", known(&FOLDERID_LocalAppData)),
            ("winAppData", known(&FOLDERID_RoamingAppData)),
            ("winSavedGames", known(&FOLDERID_SavedGames)),
            ("winDocuments", known(&FOLDERID_Documents)),
            ("winPublic", known(&FOLDERID_Public)),
            ("winProgramData", known(&FOLDERID_ProgramData)),
            ("home", known(&FOLDERID_Profile)),
        ];
        let roots = table.into_iter().filter_map(|(n, p)| p.map(|p| (n, p))).collect();
        Self { roots, game_dirs }
    }

    pub fn root(&self, name: &str) -> Option<&Path> {
        self.roots.iter().find(|r| r.0 == name).map(|r| r.1.as_path())
    }

    /// Replace the longest known prefix with a token, so the path works for another Windows user.
    pub fn tokenize(&self, path: &Path) -> String {
        let full = path.to_string_lossy().into_owned();
        for dir in &self.game_dirs {
            if let Some(rest) = strip_ci(&full, &dir.to_string_lossy()) {
                let (name, tail) = rest.split_once('\\').unwrap_or((rest, ""));
                return format!("<base:{name}>\\{tail}");
            }
        }
        let best = self
            .roots
            .iter()
            .filter_map(|(n, r)| strip_ci(&full, &r.to_string_lossy()).map(|rest| (n, rest)))
            .min_by_key(|(_, rest)| rest.len());
        match best {
            Some((n, rest)) => format!("<{n}>\\{rest}"),
            None => full,
        }
    }

    /// Turn a token path back into a real one. Refuses anything that could escape its root.
    pub fn expand(&self, token: &str) -> Result<PathBuf, String> {
        if let Some(t) = token.strip_prefix('<') {
            let (head, rest) = t.split_once(">\\").ok_or("Path backup tidak dikenali")?;
            let rest = safe_relative(rest)?;
            if let Some(game) = head.strip_prefix("base:") {
                let game = safe_relative(game)?;
                return self
                    .game_dirs
                    .iter()
                    .map(|d| d.join(&game))
                    .find(|p| p.is_dir())
                    .map(|p| p.join(rest))
                    .ok_or_else(|| format!("Folder instalasi \"{}\" tidak ketemu. Tambahkan folder game di Pengaturan.", game.display()));
            }
            let root = self.root(head).ok_or("Jenis folder di backup tidak dikenali")?;
            return Ok(root.join(rest));
        }
        // Manually added folders outside the known roots keep their absolute path.
        let p = PathBuf::from(token);
        if !p.is_absolute() || p.components().any(|c| c == Component::ParentDir) || p.parent().is_none() {
            return Err("Path backup tidak aman".into());
        }
        Ok(p)
    }
}

fn strip_ci<'a>(full: &'a str, root: &str) -> Option<&'a str> {
    let root = root.trim_end_matches('\\');
    let head = full.get(..root.len())?;
    if head.to_lowercase() != root.to_lowercase() {
        return None;
    }
    full[root.len()..].strip_prefix('\\').filter(|r| !r.is_empty())
}

/// Only plain names: no "..", no drive letters, no leading separator, not empty.
pub fn safe_relative(s: &str) -> Result<PathBuf, String> {
    let s = s.replace('/', "\\");
    let p = PathBuf::from(&s);
    let ok = !s.is_empty() && !s.contains(':') && p.components().all(|c| matches!(c, Component::Normal(_)));
    if ok { Ok(p) } else { Err(format!("Path tidak aman di dalam backup: {s}")) }
}
