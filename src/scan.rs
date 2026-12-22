//! Find save files: the manifest, Steam-emulator folders, Unreal folders and manual folders.

use crate::manifest::Entry;
use crate::paths::Env;
use crate::store::Custom;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Clone)]
pub struct Item {
    pub path: PathBuf,
    pub token: String,
}

#[derive(Clone)]
pub struct Game {
    pub name: String,
    pub steam_id: Option<u64>,
    pub items: Vec<Item>,
    pub size: u64,
    pub files: usize,
    /// Newest file, unix seconds.
    pub modified: u64,
    /// Changes whenever any save file changes.
    pub signature: String,
}

pub struct FileInfo {
    pub path: PathBuf,
    /// Path inside the item; empty when the item is itself a file.
    pub rel: PathBuf,
    pub size: u64,
    pub modified: u64,
}

pub fn files_of(root: &Path) -> Vec<FileInfo> {
    fn walk(p: &Path, root: &Path, depth: usize, out: &mut Vec<FileInfo>) {
        let Ok(meta) = std::fs::symlink_metadata(p) else { return };
        if meta.is_file() {
            let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            let rel = p.strip_prefix(root).unwrap_or(Path::new("")).to_path_buf();
            out.push(FileInfo { path: p.to_path_buf(), rel, size: meta.len(), modified });
        } else if meta.is_dir() && depth < 12 && out.len() < 20_000 {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                walk(&e.path(), root, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, 0, &mut out);
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

pub fn wildcard(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < n.len() {
        if i < p.len() && p[i] == '*' {
            star = Some(i);
            mark = j;
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if let Some(s) = star {
            i = s + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

/// Directory listings are cached: tens of thousands of games ask about the same few folders.
#[derive(Default)]
struct Cache(HashMap<PathBuf, Vec<String>>);

impl Cache {
    fn list(&mut self, dir: &Path) -> &[String] {
        self.0.entry(dir.to_path_buf()).or_insert_with(|| {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
    }

    fn matches(&mut self, start: &Path, parts: &[&str]) -> Vec<PathBuf> {
        let mut found = vec![start.to_path_buf()];
        for part in parts {
            let mut next = Vec::new();
            for dir in &found {
                let glob = part.contains(['*', '?']);
                for name in self.list(dir) {
                    let hit = if glob { wildcard(part, name) } else { name.eq_ignore_ascii_case(part) };
                    if hit {
                        next.push(dir.join(name));
                    }
                }
            }
            found = next;
            if found.is_empty() || found.len() > 500 {
                break;
            }
        }
        if found.len() > 500 { Vec::new() } else { found }
    }
}

/// Resolve one manifest path into existing files or folders.
fn resolve(pattern: &str, entry: &Entry, env: &Env, steam_roots: &[PathBuf], user: &str, cache: &mut Cache) -> Vec<PathBuf> {
    let Some((head, rest)) = pattern.strip_prefix('<').and_then(|p| p.split_once('>')) else { return Vec::new() };
    let rest = rest.trim_start_matches('/');
    let starts: Vec<PathBuf> = match head {
        "base" => env
            .game_dirs
            .iter()
            .flat_map(|d| entry.install_dirs.iter().map(move |i| d.join(i)))
            .filter(|p| p.is_dir())
            .collect(),
        "root" => steam_roots.to_vec(),
        other => env.root(other).map(Path::to_path_buf).into_iter().collect(),
    };
    if starts.is_empty() {
        return Vec::new();
    }
    let id = entry.steam_id.map_or_else(|| "*".into(), |i| i.to_string());
    let rest = rest
        .replace("<storeUserId>", "*")
        .replace("<storeGameId>", &id)
        .replace("<osUserName>", user)
        .replace("<game>", entry.install_dirs.first().map_or(entry.name.as_str(), String::as_str));
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    // A pattern without a fixed name ("<winDocuments>/*") would swallow unrelated files.
    let specific = parts.iter().any(|p| !p.contains(['*', '?']) && !["my games", "saved games", "userdata"].contains(&p.to_lowercase().as_str()));
    if !specific || rest.contains('<') || parts.contains(&"..") {
        return Vec::new();
    }
    starts.iter().flat_map(|s| cache.matches(s, &parts)).collect()
}

fn emulator_roots(env: &Env, steam_roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(a) = env.root("winAppData") {
        v.extend(["GSE Saves", "Goldberg SteamEmu Saves", "SteamLAN", "Steam\\CODEX"].map(|s| a.join(s)));
    }
    if let Some(p) = env.root("winPublic") {
        v.extend(["Documents\\OnlineFix", "Documents\\Steam\\RUNE", "Documents\\Steam\\CODEX"].map(|s| p.join(s)));
    }
    for r in steam_roots {
        for user in std::fs::read_dir(r.join("userdata")).into_iter().flatten().flatten() {
            v.push(user.path());
        }
    }
    v
}

/// Unreal games keep "<name>\Saved\SaveGames" in LocalAppData, one or two levels deep.
fn unreal(env: &Env) -> Vec<(String, PathBuf)> {
    let Some(local) = env.root("winLocalAppData") else { return Vec::new() };
    let dirs = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>();
    let mut out = Vec::new();
    for a in dirs(local) {
        let mut candidates = vec![a.clone()];
        candidates.extend(dirs(&a));
        for c in candidates {
            let save = c.join("Saved").join("SaveGames");
            if save.is_dir() {
                let name = c.file_name().unwrap_or_default().to_string_lossy().into_owned();
                out.push((name, save));
            }
        }
    }
    out
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

fn inside(child: &str, parent: &str) -> bool {
    child == parent || child.strip_prefix(parent).is_some_and(|r| r.starts_with('\\'))
}

pub fn scan(manifest: &[Entry], env: &Env, steam_roots: &[PathBuf], custom: &[Custom]) -> Vec<Game> {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let mut cache = Cache::default();
    let mut found: BTreeMap<String, (Option<u64>, Vec<PathBuf>)> = BTreeMap::new();
    let mut by_id: HashMap<u64, &str> = HashMap::new();

    for e in manifest {
        if let Some(id) = e.steam_id {
            by_id.insert(id, &e.name);
        }
        let hits: Vec<PathBuf> = e.files.iter().flat_map(|p| resolve(p, e, env, steam_roots, &user, &mut cache)).collect();
        if !hits.is_empty() {
            found.entry(e.name.clone()).or_insert((e.steam_id, Vec::new())).1.extend(hits);
        }
    }

    for root in emulator_roots(env, steam_roots) {
        for dir in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let Ok(id) = dir.file_name().to_string_lossy().parse::<u64>() else { continue };
            // Steam's own folders (client settings, screenshots) are not games.
            if id < 10 || [760, 7, 241100, 431960].contains(&id) || files_of(&dir.path()).is_empty() {
                continue;
            }
            let name = by_id.get(&id).map_or_else(|| format!("Game Steam {id}"), |n| n.to_string());
            found.entry(name).or_insert((Some(id), Vec::new())).1.push(dir.path());
        }
    }

    for (name, path) in unreal(env) {
        let p = lower(&path);
        let known = found.values().any(|(_, v)| v.iter().any(|q| inside(&lower(q), &p) || inside(&p, &lower(q))));
        if !known {
            found.entry(name).or_insert((None, Vec::new())).1.push(path);
        }
    }

    for c in custom {
        if c.path.exists() {
            found.entry(c.name.clone()).or_insert((None, Vec::new())).1.push(c.path.clone());
        }
    }

    let mut games: Vec<Game> = found.into_iter().filter_map(|(n, (id, paths))| build(n, id, paths, env)).collect();
    games.sort_by(|a, b| b.modified.cmp(&a.modified));
    games
}

fn build(name: String, steam_id: Option<u64>, mut paths: Vec<PathBuf>, env: &Env) -> Option<Game> {
    // Drop duplicates and anything already covered by a parent folder.
    paths.sort_by_key(|p| lower(p).len());
    let mut kept: Vec<PathBuf> = Vec::new();
    let mut seen = HashSet::new();
    for p in paths {
        let l = lower(&p);
        if seen.insert(l.clone()) && !kept.iter().any(|k| inside(&l, &lower(k))) {
            kept.push(p);
        }
    }
    kept.sort();
    let (mut size, mut files, mut modified) = (0, 0, 0);
    let mut hash = 0xcbf29ce484222325u64;
    let mut items = Vec::new();
    for path in kept {
        let list = files_of(&path);
        if list.is_empty() {
            continue;
        }
        let token = env.tokenize(&path);
        for f in &list {
            size += f.size;
            files += 1;
            modified = modified.max(f.modified);
            for b in format!("{token}|{}|{}|{};", f.rel.display(), f.size, f.modified).bytes() {
                hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
        items.push(Item { path, token });
    }
    (!items.is_empty()).then(|| Game { name, steam_id, items, size, files, modified, signature: format!("{hash:016x}") })
}

/// Places where Steam itself may be installed.
pub fn steam_roots(game_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from(r"C:\Program Files (x86)\Steam")];
    // "<library>\steamapps\common" -> "<library>"
    v.extend(game_dirs.iter().filter_map(|d| d.parent()?.parent().map(Path::to_path_buf)));
    v.retain(|p| p.join("userdata").is_dir() || p.join("steamapps").is_dir());
    v.sort();
    v.dedup();
    v
}
