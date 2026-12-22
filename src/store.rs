//! Settings, the encrypted login token and the app's data folders.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};

#[derive(Serialize, Deserialize, Clone)]
pub struct Custom {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Config {
    pub custom: Vec<Custom>,
    /// Setup steps the user ticked off.
    pub guide: [bool; 2],
    pub game_dirs: Vec<PathBuf>,
    pub client_id: String,
    pub client_secret: String,
    /// Game name -> signature of the files at the last backup.
    pub backed: HashMap<String, String>,
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = base.join("SaveVault");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

impl Config {
    pub fn load() -> Self {
        std::fs::read(data_dir().join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(data_dir().join("config.json"), b);
        }
    }
}

fn dpapi(input: &[u8], protect: bool) -> Option<Vec<u8>> {
    let src = CRYPT_INTEGER_BLOB { cbData: input.len() as u32, pbData: input.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if protect {
            CryptProtectData(&src, None, None, None, None, 0, &mut out).ok()?;
        } else {
            CryptUnprotectData(&src, None, None, None, None, 0, &mut out).ok()?;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(v)
    }
}

pub fn save_token(refresh: &str) {
    if let Some(b) = dpapi(refresh.as_bytes(), true) {
        let _ = std::fs::write(data_dir().join("token.bin"), b);
    }
}

pub fn load_token() -> Option<String> {
    let b = std::fs::read(data_dir().join("token.bin")).ok()?;
    String::from_utf8(dpapi(&b, false)?).ok()
}

pub fn delete_token() {
    let _ = std::fs::remove_file(data_dir().join("token.bin"));
}
