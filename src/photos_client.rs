use crate::authstore::AuthManager;
use crate::photos_models::*;
use crate::retry::{RetryPolicy, with_retry};
use std::fmt;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const BASE_URL: &str = "https://photoslibrary.googleapis.com";
const DEFAULT_CHUNK_GRANULARITY: u64 = 262_144;
const TARGET_CHUNK: u64 = 8 * 1024 * 1024;

#[derive(Debug)]
pub enum ApiError {
    Transport(String),
    Status { code: u16, body: String },
    Auth(String),
    Protocol(String),
}

impl ApiError {
    pub fn retryable(&self) -> bool {
        match self {
            ApiError::Transport(_) => true,
            ApiError::Status { code, .. } => *code == 429 || (500..600).contains(code),
            _ => false,
        }
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            ApiError::Status { code, .. } => Some(*code),
            _ => None,
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Transport(m) => write!(f, "kesalahan jaringan: {m}"),
            ApiError::Status { code, body } => {
                write!(f, "HTTP {code}: {}", body.trim())
            }
            ApiError::Auth(m) => write!(f, "autentikasi: {m}"),
            ApiError::Protocol(m) => write!(f, "protokol: {m}"),
        }
    }
}

impl std::error::Error for ApiError {}

pub struct NewItem {
    pub file_name: String,
    pub upload_token: String,
    pub description: Option<String>,
}

pub struct BatchResult {
    pub media_item_id: Option<String>,
    pub ok: bool,
    pub message: String,
}

#[derive(Clone)]
pub struct AlbumInfo {
    pub id: String,
    pub title: String,
}

/// Abstraksi API Google Photos Library (memudahkan pengujian tanpa jaringan).
pub trait PhotosApi: Send + Sync {
    fn upload_raw(&self, bytes: &[u8], mime: &str) -> Result<String, ApiError>;
    fn upload_resumable(&self, path: &Path, mime: &str, size: u64) -> Result<String, ApiError>;
    fn batch_create(
        &self,
        album_id: Option<&str>,
        items: &[NewItem],
    ) -> Result<Vec<BatchResult>, ApiError>;
    fn list_albums(&self) -> Result<Vec<AlbumInfo>, ApiError>;
    fn create_album(&self, title: &str) -> Result<AlbumInfo, ApiError>;
}

pub struct UreqPhotosApi {
    agent: ureq::Agent,
    auth: Arc<AuthManager>,
    policy: RetryPolicy,
    base: String,
}

impl UreqPhotosApi {
    pub fn new(auth: Arc<AuthManager>, max_retries: u32) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(600))
            .build();
        Self {
            agent,
            auth,
            policy: RetryPolicy::new(max_retries),
            base: BASE_URL.to_string(),
        }
    }

    fn bearer(&self) -> Result<String, ApiError> {
        self.auth
            .access_token()
            .map_err(|e| ApiError::Auth(e.to_string()))
    }

    /// Menjalankan request dengan token, refresh sekali bila 401.
    fn authed<T>(&self, f: impl Fn(&str) -> Result<T, ApiError>) -> Result<T, ApiError> {
        let token = self.bearer()?;
        match f(&token) {
            Err(ApiError::Status { code: 401, .. }) => {
                self.auth
                    .force_refresh()
                    .map_err(|e| ApiError::Auth(e.to_string()))?;
                let token = self.bearer()?;
                f(&token)
            }
            other => other,
        }
    }
}

impl PhotosApi for UreqPhotosApi {
    fn upload_raw(&self, bytes: &[u8], mime: &str) -> Result<String, ApiError> {
        with_retry(&self.policy, || {
            self.authed(|token| {
                let response = self
                    .agent
                    .post(&format!("{}/v1/uploads", self.base))
                    .set("Authorization", &format!("Bearer {token}"))
                    .set("Content-Type", "application/octet-stream")
                    .set("X-Goog-Upload-Content-Type", mime)
                    .set("X-Goog-Upload-Protocol", "raw")
                    .send_bytes(bytes)
                    .map_err(map_err)?;
                response
                    .into_string()
                    .map(|s| s.trim().to_string())
                    .map_err(|e| ApiError::Protocol(e.to_string()))
            })
        })
    }

    fn upload_resumable(&self, path: &Path, mime: &str, size: u64) -> Result<String, ApiError> {
        with_retry(&self.policy, || self.resumable_once(path, mime, size))
    }

    fn batch_create(
        &self,
        album_id: Option<&str>,
        items: &[NewItem],
    ) -> Result<Vec<BatchResult>, ApiError> {
        let request = BatchCreateRequest {
            album_id,
            new_media_items: items
                .iter()
                .map(|item| NewMediaItem {
                    description: item.description.as_deref(),
                    simple_media_item: SimpleMediaItem {
                        file_name: &item.file_name,
                        upload_token: &item.upload_token,
                    },
                })
                .collect(),
        };
        let body = serde_json::to_value(&request).map_err(|e| ApiError::Protocol(e.to_string()))?;

        with_retry(&self.policy, || {
            self.authed(|token| {
                let response = self
                    .agent
                    .post(&format!("{}/v1/mediaItems:batchCreate", self.base))
                    .set("Authorization", &format!("Bearer {token}"))
                    .set("Content-Type", "application/json")
                    .send_json(body.clone())
                    .map_err(map_err)?;
                let parsed: BatchCreateResponse = response
                    .into_json()
                    .map_err(|e| ApiError::Protocol(e.to_string()))?;
                Ok(parsed
                    .new_media_item_results
                    .into_iter()
                    .map(|r| {
                        let code = r.status.as_ref().and_then(|s| s.code).unwrap_or(0);
                        let message = r
                            .status
                            .as_ref()
                            .and_then(|s| s.message.clone())
                            .unwrap_or_default();
                        BatchResult {
                            media_item_id: r.media_item.and_then(|m| m.id),
                            ok: code == 0,
                            message,
                        }
                    })
                    .collect())
            })
        })
    }

    fn list_albums(&self) -> Result<Vec<AlbumInfo>, ApiError> {
        let mut out = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let mut url = format!("{}/v1/albums?pageSize=50", self.base);
            if let Some(token) = &page {
                url.push_str(&format!("&pageToken={token}"));
            }
            let response: ListAlbumsResponse = with_retry(&self.policy, || {
                self.authed(|token| {
                    self.agent
                        .get(&url)
                        .set("Authorization", &format!("Bearer {token}"))
                        .call()
                        .map_err(map_err)?
                        .into_json()
                        .map_err(|e| ApiError::Protocol(e.to_string()))
                })
            })?;
            for album in response.albums {
                out.push(AlbumInfo {
                    id: album.id,
                    title: album.title.unwrap_or_default(),
                });
            }
            match response.next_page_token {
                Some(t) if !t.is_empty() => page = Some(t),
                _ => break,
            }
        }
        Ok(out)
    }

    fn create_album(&self, title: &str) -> Result<AlbumInfo, ApiError> {
        let body = serde_json::to_value(CreateAlbumRequest {
            album: CreateAlbumBody { title },
        })
        .map_err(|e| ApiError::Protocol(e.to_string()))?;

        let album: Album = with_retry(&self.policy, || {
            self.authed(|token| {
                self.agent
                    .post(&format!("{}/v1/albums", self.base))
                    .set("Authorization", &format!("Bearer {token}"))
                    .set("Content-Type", "application/json")
                    .send_json(body.clone())
                    .map_err(map_err)?
                    .into_json()
                    .map_err(|e| ApiError::Protocol(e.to_string()))
            })
        })?;
        Ok(AlbumInfo {
            id: album.id,
            title: album.title.unwrap_or_default(),
        })
    }
}

impl UreqPhotosApi {
    fn resumable_once(&self, path: &Path, mime: &str, size: u64) -> Result<String, ApiError> {
        let (session_url, granularity) = self.authed(|token| {
            let response = self
                .agent
                .post(&format!("{}/v1/uploads", self.base))
                .set("Authorization", &format!("Bearer {token}"))
                .set("Content-Length", "0")
                .set("X-Goog-Upload-Command", "start")
                .set("X-Goog-Upload-Content-Type", mime)
                .set("X-Goog-Upload-Protocol", "resumable")
                .set("X-Goog-Upload-Raw-Size", &size.to_string())
                .call()
                .map_err(map_err)?;
            let url = response
                .header("X-Goog-Upload-URL")
                .map(|s| s.to_string())
                .ok_or_else(|| ApiError::Protocol("X-Goog-Upload-URL tidak ada".into()))?;
            let granularity = response
                .header("X-Goog-Upload-Chunk-Granularity")
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|g| *g > 0)
                .unwrap_or(DEFAULT_CHUNK_GRANULARITY);
            Ok((url, granularity))
        })?;

        let chunk_size = (TARGET_CHUNK / granularity).max(1) * granularity;
        let mut file = std::fs::File::open(path).map_err(|e| ApiError::Transport(e.to_string()))?;
        let mut buffer = vec![0u8; chunk_size as usize];
        let mut offset: u64 = 0;

        while offset < size {
            let want = (size - offset).min(chunk_size) as usize;
            let read = read_full(&mut file, &mut buffer[..want])
                .map_err(|e| ApiError::Transport(e.to_string()))?;
            if read == 0 {
                return Err(ApiError::Protocol(
                    "file berakhir lebih awal dari yang diharapkan".into(),
                ));
            }
            let last = offset + read as u64 >= size;
            let command = if last { "upload, finalize" } else { "upload" };
            let chunk_offset = offset;

            let token = with_retry(&self.policy, || {
                self.authed(|bearer| {
                    let response = self
                        .agent
                        .post(&session_url)
                        .set("Authorization", &format!("Bearer {bearer}"))
                        .set("Content-Length", &read.to_string())
                        .set("X-Goog-Upload-Command", command)
                        .set("X-Goog-Upload-Offset", &chunk_offset.to_string())
                        .send_bytes(&buffer[..read])
                        .map_err(map_err)?;
                    response
                        .into_string()
                        .map_err(|e| ApiError::Protocol(e.to_string()))
                })
            })?;

            offset += read as u64;
            if last {
                return Ok(token.trim().to_string());
            }
        }
        Err(ApiError::Protocol("upload tidak selesai".into()))
    }
}

fn read_full<R: Read>(reader: &mut R, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        match reader.read(&mut buf[total..])? {
            0 => break,
            n => total += n,
        }
    }
    Ok(total)
}

fn map_err(error: ureq::Error) -> ApiError {
    match error {
        ureq::Error::Status(code, response) => ApiError::Status {
            code,
            body: response.into_string().unwrap_or_default(),
        },
        ureq::Error::Transport(t) => ApiError::Transport(t.to_string()),
    }
}
