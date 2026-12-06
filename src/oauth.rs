use anyhow::{Context, Result, anyhow};
use base64::Engine;
use rand::RngExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// Scope minimum: upload + baca album buatan aplikasi (untuk cari album by judul).
pub const SCOPE: &str = "https://www.googleapis.com/auth/photoslibrary.appendonly \
                          https://www.googleapis.com/auth/photoslibrary.readonly.appcreateddata";

#[derive(Debug, Clone)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

#[derive(Debug, Clone)]
pub struct OAuth {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenSet {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    pub expires_at: i64,
    #[serde(default)]
    pub scope: String,
    #[serde(default = "default_token_type")]
    pub token_type: String,
}

fn default_token_type() -> String {
    "Bearer".to_string()
}

impl OAuth {
    pub fn new(client_id: String, client_secret: String) -> Self {
        Self {
            client_id,
            client_secret,
        }
    }

    pub fn new_pkce() -> Pkce {
        let verifier = random_b64url(32);
        let mut hasher = Sha256::new();
        hasher.update(verifier.as_bytes());
        let challenge = b64url(&hasher.finalize());
        Pkce {
            verifier,
            challenge,
        }
    }

    pub fn new_state() -> String {
        random_b64url(16)
    }

    pub fn build_auth_url(
        &self,
        redirect_uri: &str,
        pkce: &Pkce,
        state: &str,
        force: bool,
    ) -> String {
        let mut url = format!(
            "{AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline",
            enc(&self.client_id),
            enc(redirect_uri),
            enc(SCOPE),
            enc(&pkce.challenge),
            enc(state),
        );
        if force {
            url.push_str("&prompt=consent");
        }
        url
    }

    pub fn exchange_code(
        &self,
        code: &str,
        redirect_uri: &str,
        verifier: &str,
    ) -> Result<TokenSet> {
        let params = [
            ("client_id", self.client_id.as_str()),
            ("client_secret", self.client_secret.as_str()),
            ("code", code),
            ("code_verifier", verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
        ];
        self.token_request(&params)
    }

    pub fn refresh(&self, refresh_token: &str) -> Result<TokenSet> {
        let params = [
            ("client_id", self.client_id.as_str()),
            ("client_secret", self.client_secret.as_str()),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ];
        self.token_request(&params)
    }

    fn token_request(&self, params: &[(&str, &str)]) -> Result<TokenSet> {
        let form = params
            .iter()
            .map(|(k, v)| format!("{k}={}", enc(v)))
            .collect::<Vec<_>>()
            .join("&");
        let response = ureq::post(TOKEN_URL)
            .set("Content-Type", "application/x-www-form-urlencoded")
            .send_string(&form)
            .map_err(|e| anyhow!("permintaan token gagal: {e}"))?;
        let raw: TokenResponse = response.into_json().context("respons token tidak valid")?;
        let now = chrono::Utc::now().timestamp();
        Ok(TokenSet {
            access_token: raw.access_token,
            refresh_token: raw.refresh_token,
            expires_at: now + raw.expires_in.unwrap_or(3600),
            scope: raw.scope.unwrap_or_default(),
            token_type: raw.token_type.unwrap_or_else(default_token_type),
        })
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
    token_type: Option<String>,
}

fn random_b64url(len: usize) -> String {
    let mut rng = rand::rng();
    let bytes: Vec<u8> = (0..len).map(|_| rng.random::<u8>()).collect();
    b64url(&bytes)
}

fn b64url(data: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

fn enc(s: &str) -> String {
    urlencoding::encode(s).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_url_contains_required_params() {
        let o = OAuth::new("cid".into(), "secret".into());
        let pkce = Pkce {
            verifier: "v".into(),
            challenge: "chal".into(),
        };
        let url = o.build_auth_url("http://127.0.0.1:1234", &pkce, "st", true);
        assert!(url.starts_with(AUTH_URL));
        assert!(url.contains("client_id=cid"));
        assert!(url.contains("code_challenge=chal"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("state=st"));
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("prompt=consent"));
        assert!(url.contains("photoslibrary.appendonly"));
    }

    #[test]
    fn pkce_challenge_is_sha256_of_verifier() {
        let pkce = OAuth::new_pkce();
        let mut hasher = Sha256::new();
        hasher.update(pkce.verifier.as_bytes());
        assert_eq!(pkce.challenge, b64url(&hasher.finalize()));
    }
}
