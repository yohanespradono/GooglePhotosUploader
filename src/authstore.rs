use crate::cli::AuthOpts;
use crate::oauth::{OAuth, TokenSet};
use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct Paths {
    pub config: PathBuf,
    pub token: PathBuf,
}

/// Direktori config default: `$XDG_CONFIG_HOME/gpmfix` atau `~/.config/gpmfix`.
pub fn config_dir() -> PathBuf {
    if let Some(x) = std::env::var_os("XDG_CONFIG_HOME")
        && !x.is_empty()
    {
        return PathBuf::from(x).join("gpmfix");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".config").join("gpmfix");
    }
    PathBuf::from(".gpmfix")
}

pub fn resolve_paths(opts: &AuthOpts) -> Paths {
    let base = config_dir();
    let config = opts
        .config
        .clone()
        .or_else(|| std::env::var_os("GPMFIX_CONFIG").map(PathBuf::from))
        .unwrap_or_else(|| base.join("config.json"));
    let token = opts
        .token
        .clone()
        .or_else(|| std::env::var_os("GPMFIX_TOKEN").map(PathBuf::from))
        .unwrap_or_else(|| base.join("token.json"));
    Paths { config, token }
}

#[derive(Deserialize)]
struct ConfigFile {
    client_id: String,
    client_secret: String,
}

/// Menentukan kredensial OAuth dari flag → env → file config.
pub fn resolve_credentials(opts: &AuthOpts, paths: &Paths) -> Result<OAuth> {
    let file = read_config(paths).ok();
    let client_id = opts
        .client_id
        .clone()
        .or_else(|| std::env::var("GPMFIX_CLIENT_ID").ok())
        .or_else(|| file.as_ref().map(|c| c.client_id.clone()))
        .ok_or_else(|| {
            anyhow!(
                "client_id tidak ditemukan. Set GPMFIX_CLIENT_ID, isi {}, atau pakai --client-id.",
                paths.config.display()
            )
        })?;
    let client_secret = opts
        .client_secret
        .clone()
        .or_else(|| std::env::var("GPMFIX_CLIENT_SECRET").ok())
        .or_else(|| file.as_ref().map(|c| c.client_secret.clone()))
        .ok_or_else(|| {
            anyhow!(
                "client_secret tidak ditemukan. Set GPMFIX_CLIENT_SECRET, isi {}, atau pakai --client-secret.",
                paths.config.display()
            )
        })?;
    Ok(OAuth::new(client_id, client_secret))
}

fn read_config(paths: &Paths) -> Result<ConfigFile> {
    let text = std::fs::read_to_string(&paths.config)
        .with_context(|| format!("gagal membaca config {}", paths.config.display()))?;
    Ok(serde_json::from_str(&text)?)
}

pub fn load_token(path: &Path) -> Result<Option<TokenSet>> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("gagal membaca token {}", path.display()))?;
    Ok(Some(serde_json::from_str(&text)?))
}

pub fn save_token(path: &Path, token: &TokenSet) -> Result<()> {
    let json = serde_json::to_string_pretty(token)?;
    write_secret(path, json.as_bytes())
}

#[cfg(unix)]
fn write_secret(path: &Path, data: &[u8]) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(not(unix))]
fn write_secret(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Penyimpan token dengan refresh otomatis.
pub struct AuthManager {
    oauth: OAuth,
    token_path: PathBuf,
    token: Mutex<Option<TokenSet>>,
}

impl AuthManager {
    pub fn new(oauth: OAuth, token_path: PathBuf) -> Result<Self> {
        let token = load_token(&token_path)?;
        Ok(Self {
            oauth,
            token_path,
            token: Mutex::new(token),
        })
    }

    /// Mengembalikan access token yang valid, refresh bila hampir kedaluwarsa.
    pub fn access_token(&self) -> Result<String> {
        let mut guard = self.token.lock().unwrap();
        let (access, refresh, expires_at) = {
            let t = guard
                .as_ref()
                .ok_or_else(|| anyhow!("belum login. Jalankan `gpmfix auth login`."))?;
            (
                t.access_token.clone(),
                t.refresh_token.clone(),
                t.expires_at,
            )
        };
        let now = chrono::Utc::now().timestamp();
        if now < expires_at - 60 {
            return Ok(access);
        }
        let refresh = refresh
            .ok_or_else(|| anyhow!("refresh token tidak ada; jalankan `gpmfix auth login`."))?;
        let merged = self.refresh_and_store(&refresh)?;
        *guard = Some(merged.clone());
        Ok(merged.access_token)
    }

    /// Memaksa refresh (mis. setelah 401).
    pub fn force_refresh(&self) -> Result<()> {
        let mut guard = self.token.lock().unwrap();
        let refresh = guard
            .as_ref()
            .and_then(|t| t.refresh_token.clone())
            .ok_or_else(|| anyhow!("refresh token tidak ada; jalankan `gpmfix auth login`."))?;
        let merged = self.refresh_and_store(&refresh)?;
        *guard = Some(merged);
        Ok(())
    }

    fn refresh_and_store(&self, refresh: &str) -> Result<TokenSet> {
        let mut merged = self.oauth.refresh(refresh)?;
        if merged.refresh_token.is_none() {
            merged.refresh_token = Some(refresh.to_string());
        }
        save_token(&self.token_path, &merged)?;
        Ok(merged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_roundtrip_and_permissions() {
        let dir = std::env::temp_dir().join(format!("gpmfix-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("token.json");
        let token = TokenSet {
            access_token: "a".into(),
            refresh_token: Some("r".into()),
            expires_at: 123,
            scope: "s".into(),
            token_type: "Bearer".into(),
        };
        save_token(&path, &token).unwrap();
        let loaded = load_token(&path).unwrap().unwrap();
        assert_eq!(loaded.access_token, "a");
        assert_eq!(loaded.refresh_token.as_deref(), Some("r"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        std::fs::remove_dir_all(&dir).ok();
    }
}
