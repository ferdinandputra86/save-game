//! Google Drive: OAuth for desktop apps (loopback + PKCE), scope drive.file.

use crate::store;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const FILES: &str = "https://www.googleapis.com/drive/v3/files";
const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3/files?uploadType=resumable";
const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const FOLDER: &str = "application/vnd.google-apps.folder";
const ROOT: &str = "SaveVault";

fn net(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(401) => "Login Google sudah tidak berlaku. Hubungkan ulang di Pengaturan.".into(),
        ureq::Error::StatusCode(403) => "Google menolak akses. Pastikan Drive API sudah diaktifkan dan kuota Drive masih ada.".into(),
        ureq::Error::StatusCode(c) => format!("Google Drive menjawab error {c}. Coba lagi sebentar."),
        e => format!("Tidak bisa menghubungi Google Drive ({e}). Cek koneksi internet."),
    }
}

/// Reads client_id and client_secret from the JSON downloaded from Google Cloud Console.
pub fn parse_client(json: &[u8]) -> Result<(String, String), String> {
    let v: Value = serde_json::from_slice(json).map_err(|_| "File ini bukan JSON.".to_string())?;
    let c = &v["installed"];
    match (c["client_id"].as_str(), c["client_secret"].as_str()) {
        (Some(i), Some(s)) => Ok((i.into(), s.into())),
        _ => Err("Ini bukan file OAuth client tipe \"Desktop app\".".into()),
    }
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
}

fn random() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("system random");
    URL_SAFE_NO_PAD.encode(b)
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// Waits for the browser to come back to 127.0.0.1 with the authorization code.
fn wait_code(listener: TcpListener, state: &str) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let end = Instant::now() + Duration::from_secs(180);
    while Instant::now() < end {
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut line = String::new();
        if BufReader::new(&stream).read_line(&mut line).is_err() {
            continue;
        }
        let query = line.split_whitespace().nth(1).and_then(|p| p.split_once('?')).map_or("", |q| q.1);
        let get = |k: &str| query.split('&').find_map(|kv| kv.split_once('=').filter(|x| x.0 == k).map(|x| x.1.to_string()));
        if get("state").as_deref() != Some(state) {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        }
        let code = get("code");
        let body = if code.is_some() { "Berhasil! Tutup tab ini dan kembali ke SaveVault." } else { "Login dibatalkan." };
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        // The code arrives percent-encoded ("4%2F0A..."); the token request encodes it again.
        return code.map(|c| c.replace("%2F", "/").replace("%2f", "/")).ok_or_else(|| "Login dibatalkan.".into());
    }
    Err("Waktu login habis. Coba klik Hubungkan lagi.".into())
}

fn token_request(form: &[(&str, &str)]) -> Result<Tokens, String> {
    ureq::post(TOKEN)
        .send_form(form.iter().copied())
        .map_err(|e| match e {
            ureq::Error::StatusCode(400 | 401) => "Login Google ditolak atau kedaluwarsa. Hubungkan ulang di Pengaturan.".into(),
            e => net(e),
        })?
        .body_mut()
        .read_json()
        .map_err(net)
}

/// Opens the browser and stores the refresh token.
pub fn login(id: &str, secret: &str, open: impl Fn(&str)) -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("Tidak bisa membuka port lokal: {e}"))?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
    let verifier = random();
    let state = random();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    open(&format!(
        "{AUTH}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={challenge}&code_challenge_method=S256&access_type=offline&prompt=consent&state={state}",
        encode(id),
        encode(&redirect),
        encode(SCOPE)
    ));
    let code = wait_code(listener, &state)?;
    let t = token_request(&[
        ("client_id", id),
        ("client_secret", secret),
        ("code", &code),
        ("code_verifier", &verifier),
        ("grant_type", "authorization_code"),
        ("redirect_uri", &redirect),
    ])?;
    store::save_token(&t.refresh_token.ok_or("Google tidak memberi token. Coba hubungkan lagi.")?);
    Ok(())
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct DriveFile {
    pub id: String,
    pub name: String,
    pub size: Option<String>,
    #[serde(rename = "appProperties")]
    pub props: std::collections::HashMap<String, String>,
}

#[derive(Deserialize)]
struct List {
    #[serde(default)]
    files: Vec<DriveFile>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}

pub struct Drive {
    auth: String,
}

fn quote(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

struct Counting<'a, F: FnMut(f32)> {
    data: &'a [u8],
    pos: usize,
    progress: F,
}

impl<F: FnMut(f32)> Read for Counting<'_, F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = (&self.data[self.pos..]).read(buf)?;
        self.pos += n;
        (self.progress)(self.pos as f32 / self.data.len().max(1) as f32);
        Ok(n)
    }
}

impl Drive {
    pub fn connect(id: &str, secret: &str) -> Result<Self, String> {
        let refresh = store::load_token().ok_or("Google Drive belum dihubungkan.")?;
        let t = token_request(&[("client_id", id), ("client_secret", secret), ("refresh_token", &refresh), ("grant_type", "refresh_token")])?;
        Ok(Self { auth: format!("Bearer {}", t.access_token) })
    }

    fn list(&self, q: &str) -> Result<Vec<DriveFile>, String> {
        let mut all = Vec::new();
        let mut page = None;
        loop {
            let mut req = ureq::get(FILES)
                .header("Authorization", &self.auth)
                .query("q", q)
                .query("pageSize", "1000")
                .query("fields", "nextPageToken,files(id,name,size,appProperties)");
            if let Some(p) = &page {
                req = req.query("pageToken", p);
            }
            let l: List = req.call().map_err(net)?.body_mut().read_json().map_err(net)?;
            all.extend(l.files);
            page = l.next;
            if page.is_none() {
                return Ok(all);
            }
        }
    }

    fn folders(&self, parent: &str) -> Result<Vec<DriveFile>, String> {
        self.list(&format!("'{}' in parents and mimeType='{FOLDER}' and trashed=false", quote(parent)))
    }

    fn folder(&self, parent: &str, name: &str) -> Result<String, String> {
        if let Some(f) = self.folders(parent)?.into_iter().find(|f| f.name == name) {
            return Ok(f.id);
        }
        let f: DriveFile = ureq::post(FILES)
            .header("Authorization", &self.auth)
            .send_json(json!({"name": name, "mimeType": FOLDER, "parents": [parent]}))
            .map_err(net)?
            .body_mut()
            .read_json()
            .map_err(net)?;
        Ok(f.id)
    }

    pub fn upload(&self, game: &str, name: &str, data: &[u8], pc: &str, created: u64, progress: impl FnMut(f32)) -> Result<(), String> {
        let folder = self.folder(&self.folder("root", ROOT)?, game)?;
        let start = ureq::post(UPLOAD)
            .header("Authorization", &self.auth)
            .send_json(json!({"name": name, "parents": [folder], "appProperties": {"pc": pc, "created": created.to_string()}}))
            .map_err(net)?;
        let url = start.headers().get("location").and_then(|v| v.to_str().ok()).ok_or("Google Drive tidak memberi alamat upload.")?.to_string();
        let mut body = Counting { data, pos: 0, progress };
        ureq::put(&url)
            .header("Authorization", &self.auth)
            .header("Content-Length", &data.len().to_string())
            .send(ureq::SendBody::from_reader(&mut body))
            .map_err(net)?;
        Ok(())
    }

    /// Game folders that have backups.
    pub fn games(&self) -> Result<Vec<DriveFile>, String> {
        let root = self.folder("root", ROOT)?;
        let mut v = self.folders(&root)?;
        v.sort_by_key(|f| f.name.to_lowercase());
        Ok(v)
    }

    pub fn versions(&self, folder: &str) -> Result<Vec<DriveFile>, String> {
        self.list(&format!("'{}' in parents and mimeType!='{FOLDER}' and trashed=false", quote(folder)))
    }

    /// Name and email of the signed-in account.
    pub fn account(&self) -> Result<(String, String), String> {
        let v: Value = ureq::get("https://www.googleapis.com/drive/v3/about")
            .header("Authorization", &self.auth)
            .query("fields", "user(displayName,emailAddress)")
            .call()
            .map_err(net)?
            .body_mut()
            .read_json()
            .map_err(net)?;
        let get = |k: &str| v["user"][k].as_str().unwrap_or_default().to_string();
        Ok((get("displayName"), get("emailAddress")))
    }

    pub fn download(&self, id: &str) -> Result<Vec<u8>, String> {
        ureq::get(&format!("{FILES}/{}", encode(id)))
            .header("Authorization", &self.auth)
            .query("alt", "media")
            .call()
            .map_err(net)?
            .body_mut()
            .with_config()
            .limit(2 << 30)
            .read_to_vec()
            .map_err(net)
    }
}
