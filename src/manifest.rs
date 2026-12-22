//! The Ludusavi manifest (MIT, github.com/mtkennerly/ludusavi-manifest), reduced to what we need.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const URL: &str = "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Entry {
    pub name: String,
    pub steam_id: Option<u64>,
    pub install_dirs: Vec<String>,
    pub files: Vec<String>,
}

#[derive(Deserialize)]
struct RawGame {
    #[serde(default)]
    files: BTreeMap<String, RawFile>,
    #[serde(default, rename = "installDir")]
    install_dir: BTreeMap<String, serde_yaml_ng::Value>,
    #[serde(default)]
    steam: Option<RawSteam>,
}

#[derive(Deserialize, Default)]
struct RawFile {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    when: Vec<RawWhen>,
}

#[derive(Deserialize)]
struct RawWhen {
    os: Option<String>,
}

#[derive(Deserialize)]
struct RawSteam {
    id: Option<u64>,
}

pub fn parse(yaml: &[u8]) -> Result<Vec<Entry>, String> {
    let raw: BTreeMap<String, RawGame> =
        serde_yaml_ng::from_slice(yaml).map_err(|e| format!("Database game rusak: {e}"))?;
    Ok(raw
        .into_iter()
        .map(|(name, g)| {
            let files = g
                .files
                .into_iter()
                .filter(|(_, f)| {
                    let save = f.tags.is_empty() || f.tags.iter().any(|t| t == "save");
                    let win = f.when.is_empty() || f.when.iter().any(|w| w.os.as_deref().is_none_or(|o| o == "windows"));
                    save && win
                })
                .map(|(path, _)| path)
                .collect();
            Entry {
                name,
                steam_id: g.steam.and_then(|s| s.id),
                install_dirs: g.install_dir.into_keys().collect(),
                files,
            }
        })
        .collect())
}

/// Cached copy, or download it. `refresh` forces a new download.
pub fn load(dir: &Path, refresh: bool) -> Result<Vec<Entry>, String> {
    let cache = dir.join("manifest.json");
    if !refresh {
        if let Some(v) = std::fs::read(&cache).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            return Ok(v);
        }
    }
    let yaml = ureq::get(URL)
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(200 << 20).read_to_vec())
        .map_err(|e| format!("Gagal mengunduh database game ({e}). Cek koneksi internet."))?;
    let entries = parse(&yaml)?;
    if let Ok(b) = serde_json::to_vec(&entries) {
        let _ = std::fs::write(cache, b);
    }
    Ok(entries)
}
