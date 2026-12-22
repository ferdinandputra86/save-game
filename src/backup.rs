//! ZIP backups: meta.json plus data/<item>/<relative path>.

use crate::paths::{Env, safe_relative};
use crate::scan::{Game, files_of};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

#[derive(Serialize, Deserialize)]
pub struct MetaItem {
    pub token: String,
    pub is_file: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Meta {
    pub game: String,
    pub pc: String,
    pub created: u64,
    pub steam_id: Option<u64>,
    pub items: Vec<MetaItem>,
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn pc_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}

pub fn make_zip(game: &Game) -> Result<Vec<u8>, String> {
    let err = |e: &dyn std::fmt::Display| format!("Gagal membuat ZIP \"{}\": {e}. Tutup gamenya lalu coba lagi.", game.name);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let meta = Meta {
        game: game.name.clone(),
        pc: pc_name(),
        created: now(),
        steam_id: game.steam_id,
        items: game.items.iter().map(|i| MetaItem { token: i.token.clone(), is_file: i.path.is_file() }).collect(),
    };
    zip.start_file("meta.json", opts).map_err(|e| err(&e))?;
    zip.write_all(&serde_json::to_vec_pretty(&meta).map_err(|e| err(&e))?).map_err(|e| err(&e))?;
    for (i, item) in game.items.iter().enumerate() {
        for f in files_of(&item.path) {
            let mut name = format!("data/{i}");
            for part in f.rel.components() {
                name.push('/');
                name.push_str(&part.as_os_str().to_string_lossy());
            }
            let bytes = std::fs::read(&f.path).map_err(|e| err(&e))?;
            zip.start_file(name, opts).map_err(|e| err(&e))?;
            zip.write_all(&bytes).map_err(|e| err(&e))?;
        }
    }
    Ok(zip.finish().map_err(|e| err(&e))?.into_inner())
}

/// What a restore will write, fully validated before anything on disk changes.
pub struct Plan {
    pub meta: Meta,
    pub files: Vec<(PathBuf, Vec<u8>)>,
    pub targets: Vec<PathBuf>,
}

pub fn plan(data: &[u8], env: &Env) -> Result<Plan, String> {
    let bad = |e: &dyn std::fmt::Display| format!("File backup rusak: {e}");
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|e| bad(&e))?;
    let meta: Meta = serde_json::from_reader(zip.by_name("meta.json").map_err(|e| bad(&e))?).map_err(|e| bad(&e))?;
    let targets = meta.items.iter().map(|i| env.expand(&i.token)).collect::<Result<Vec<_>, _>>()?;
    let mut files = Vec::new();
    for n in 0..zip.len() {
        let mut f = zip.by_index(n).map_err(|e| bad(&e))?;
        let name = f.name().map_err(|e| bad(&e))?.into_owned();
        if name == "meta.json" || name.ends_with('/') {
            continue;
        }
        let rest = name.strip_prefix("data/").ok_or_else(|| bad(&name))?;
        let (idx, rel) = rest.split_once('/').unwrap_or((rest, ""));
        let idx: usize = idx.parse().map_err(|e| bad(&e))?;
        let item = meta.items.get(idx).ok_or_else(|| bad(&"item tidak dikenal"))?;
        let dest = match (item.is_file, rel.is_empty()) {
            (true, true) => targets[idx].clone(),
            (false, false) => targets[idx].join(safe_relative(rel)?),
            _ => return Err(bad(&name)),
        };
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).map_err(|e| bad(&e))?;
        files.push((dest, bytes));
    }
    Ok(Plan { meta, files, targets })
}

/// Back up what is there now, then overwrite. Files that are not in the backup are left alone.
pub fn apply(plan: &Plan, env: &Env, safety_dir: &Path) -> Result<Option<PathBuf>, String> {
    for (dest, _) in &plan.files {
        if dest.exists() && std::fs::OpenOptions::new().write(true).open(dest).is_err() {
            return Err(format!("File {} sedang dipakai atau terkunci. Tutup gamenya lalu coba lagi.", dest.display()));
        }
    }
    let current = Game {
        name: plan.meta.game.clone(),
        steam_id: plan.meta.steam_id,
        items: plan
            .targets
            .iter()
            .filter(|p| p.exists())
            .map(|p| crate::scan::Item { path: p.clone(), token: env.tokenize(p) })
            .collect(),
        size: 0,
        files: 0,
        modified: 0,
        signature: String::new(),
    };
    let safety = if current.items.is_empty() {
        None
    } else {
        Some(save_local(safety_dir, &current.name, &make_zip(&current)?)?)
    };
    for (dest, bytes) in &plan.files {
        let fail = |e| format!("Gagal menulis {}: {e}", dest.display());
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(fail)?;
        }
        std::fs::write(dest, bytes).map_err(fail)?;
    }
    Ok(safety)
}

pub fn folder_name(game: &str) -> String {
    let s: String = game.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches('.');
    if s.is_empty() { "_".into() } else { s.into() }
}

/// Never overwrites an older backup.
pub fn save_local(root: &Path, game: &str, data: &[u8]) -> Result<PathBuf, String> {
    let dir = root.join(folder_name(game));
    let fail = |e| format!("Gagal menyimpan backup di {}: {e}", dir.display());
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let stamp = now();
    let mut path = dir.join(format!("{stamp}_{}.zip", pc_name()));
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = dir.join(format!("{stamp}-{n}_{}.zip", pc_name()));
    }
    std::fs::write(&path, data).map_err(fail)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Entry;
    use crate::scan::{scan, wildcard};

    fn env(root: &Path) -> Env {
        Env { roots: vec![("winLocalAppData", root.join("Local")), ("home", root.to_path_buf())], game_dirs: vec![root.join("Games")] }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("savevault-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn tokens_move_between_users() {
        let a = env(Path::new(r"C:\Users\a"));
        let b = env(Path::new(r"C:\Users\b"));
        let t = a.tokenize(Path::new(r"C:\Users\a\Local\Game\Saved"));
        assert_eq!(t, r"<winLocalAppData>\Game\Saved");
        assert_eq!(b.expand(&t).unwrap(), PathBuf::from(r"C:\Users\b\Local\Game\Saved"));
    }

    #[test]
    fn unsafe_paths_are_refused() {
        let e = env(Path::new(r"C:\Users\a"));
        for bad in [r"<home>\..\x", r"<home>\C:\Windows", r"<home>\", r"<nope>\x", r"C:\", r"..\x"] {
            assert!(e.expand(bad).is_err(), "{bad}");
        }
        for bad in ["../x", "a/../../x", "/x", r"C:\x", ""] {
            assert!(safe_relative(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn zip_entry_escaping_its_folder_is_refused() {
        let e = env(Path::new(r"C:\Users\a"));
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        z.start_file("meta.json", SimpleFileOptions::default()).unwrap();
        z.write_all(br#"{"game":"g","pc":"p","created":0,"steam_id":null,"items":[{"token":"<home>\\s","is_file":false}]}"#).unwrap();
        z.start_file("data/0/../../evil", SimpleFileOptions::default()).unwrap();
        z.write_all(b"x").unwrap();
        assert!(plan(&z.finish().unwrap().into_inner(), &e).is_err());
    }

    #[test]
    fn scan_backup_restore_round_trip() {
        let root = temp("round");
        let e = env(&root);
        let save = root.join("Local/MyGame/Saved/SaveGames/slot1.sav");
        write(&save, "progress");
        let manifest = [Entry { name: "My Game".into(), files: vec!["<winLocalAppData>/MyGame/Saved".into()], ..Default::default() }];
        let games = scan(&manifest, &e, &[], &[]);
        assert_eq!(games.len(), 1, "the Unreal heuristic must not add a duplicate");
        assert_eq!((games[0].files, games[0].size), (1, 8));

        let zip = make_zip(&games[0]).unwrap();
        std::fs::write(&save, "overwritten!").unwrap();
        let safety = root.join("safety");
        let kept = apply(&plan(&zip, &e).unwrap(), &e, &safety).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&save).unwrap(), "progress");

        apply(&plan(&std::fs::read(kept).unwrap(), &e).unwrap(), &e, &safety).unwrap();
        assert_eq!(std::fs::read_to_string(&save).unwrap(), "overwritten!");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn broad_patterns_match_nothing() {
        let root = temp("broad");
        write(&root.join("Local/anything.txt"), "x");
        let manifest = [Entry { name: "Greedy".into(), files: vec!["<winLocalAppData>/*".into(), "<home>".into()], ..Default::default() }];
        assert!(scan(&manifest, &env(&root), &[], &[]).is_empty());
        assert!(wildcard("save*.dat", "Save01.DAT"));
        assert!(!wildcard("*.sav", "a.sav.bak"));
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod real_pc {
    /// Read-only: prints what the scanner finds here. `cargo test real_pc -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn print_scan() {
        let env = crate::paths::Env::system(Vec::new());
        let db = crate::manifest::load(&std::env::temp_dir(), false).unwrap();
        let t = std::time::Instant::now();
        let games = crate::scan::scan(&db, &env, &crate::scan::steam_roots(&env.game_dirs), &[]);
        println!("{} database entries, {} games, {:?}", db.len(), games.len(), t.elapsed());
        for g in games {
            // Zip every real save in memory and check it reads back identical; nothing is written.
            let plan = super::plan(&super::make_zip(&g).unwrap(), &env).unwrap();
            assert_eq!(plan.files.len(), g.files, "{}", g.name);
            for (dest, bytes) in &plan.files {
                assert_eq!(&std::fs::read(dest).unwrap(), bytes, "{}", dest.display());
            }
            println!("{} | {} files | {} KB", g.name, g.files, g.size / 1024);
            for i in &g.items {
                println!("    {}", i.token);
            }
        }
    }
}
