use crate::mime;
use crate::photos_client::{AlbumInfo, ApiError, NewItem, PhotosApi};
use crate::progress::Progress;
use crate::report::UploadEntry;
use crate::scan::{Kind, MediaFile};
use crate::sidecar;
use crate::upload_state::{self, Item, State};
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const MAX_PHOTO_BYTES: u64 = 200 * 1024 * 1024;
const MAX_VIDEO_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const BATCH_LIMIT: usize = 50;
const DESCRIPTION_MAX: usize = 1000;

pub struct UploadOptions {
    pub concurrency: usize,
    pub resumable_threshold: u64,
    pub force: bool,
    pub album: Option<String>,
    pub max_retries: u32,
}

pub struct PlanItem {
    pub path: PathBuf,
    pub rel: String,
    pub size: u64,
    pub mime: String,
    pub hash: String,
    pub description: Option<String>,
    pub is_video: bool,
    /// Alasan file dilewati (None = akan diupload).
    pub skip: Option<String>,
}

/// Membangun rencana upload: hash, dedup state, validasi batas ukuran, deskripsi.
pub fn build_plan(
    files: &[MediaFile],
    root: &Path,
    state: &State,
    force: bool,
    show_progress: bool,
) -> Result<Vec<PlanItem>> {
    let progress = Progress::new("Hash", files.len(), show_progress);
    let mut out = Vec::with_capacity(files.len());
    for file in files {
        let metadata = std::fs::metadata(&file.path)
            .with_context(|| format!("gagal membaca metadata {}", file.path.display()))?;
        let size = metadata.len();
        let rel = crate::tools::relative_to(root, &file.path)
            .to_string_lossy()
            .to_string();
        let mime_type = mime::guess(&file.path);
        let hash = hash_file(&file.path)
            .with_context(|| format!("gagal menghitung hash {}", file.path.display()))?;
        let is_video = file.kind == Kind::Video;

        let limit = if is_video {
            MAX_VIDEO_BYTES
        } else {
            MAX_PHOTO_BYTES
        };
        let skip = if size > limit {
            Some(format!("melebihi batas API ({limit} byte)"))
        } else if !force && state.contains(&hash) {
            Some("sudah diupload (state)".to_string())
        } else {
            None
        };

        let description = sidecar::find_and_parse(&file.path)
            .and_then(|s| s.description)
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
            .map(|d| truncate_chars(&d, DESCRIPTION_MAX));

        out.push(PlanItem {
            path: file.path.clone(),
            rel,
            size,
            mime: mime_type,
            hash,
            description,
            is_video,
            skip,
        });
        progress.inc(&out.last().unwrap().rel);
    }
    progress.finish();
    Ok(out)
}

/// Menjalankan upload sebenarnya (paralel byte upload, batchCreate serial).
pub fn execute(
    api: &dyn PhotosApi,
    plan: &[PlanItem],
    opts: &UploadOptions,
    state_path: &Path,
    show_progress: bool,
) -> Result<Vec<UploadEntry>> {
    let mut state = upload_state::load(state_path)?;

    let album = match &opts.album {
        Some(title) => {
            let found = ensure_album(api, title).map_err(|e| anyhow::anyhow!("album: {e}"))?;
            state.album = Some(upload_state::AlbumRef {
                title: found.title.clone(),
                id: found.id.clone(),
            });
            upload_state::save(state_path, &state)?;
            Some(found)
        }
        None => None,
    };

    let pending: Vec<usize> = plan
        .iter()
        .enumerate()
        .filter(|(_, p)| p.skip.is_none())
        .map(|(i, _)| i)
        .collect();

    let upload_progress = Progress::new("Upload", pending.len(), show_progress);
    let uploads = upload_all(api, plan, &pending, opts, &upload_progress);
    upload_progress.finish();

    let mut media_ids: Vec<Option<String>> = vec![None; plan.len()];
    let mut errors: Vec<Option<String>> = vec![None; plan.len()];

    // Kumpulkan token yang berhasil, beserta index-nya (urutan sesuai plan).
    let mut ready: Vec<(usize, String)> = Vec::new();
    for &i in &pending {
        match &uploads[i] {
            Some(Ok(token)) => ready.push((i, token.clone())),
            Some(Err(e)) => errors[i] = Some(e.to_string()),
            None => errors[i] = Some("upload tidak dijalankan".to_string()),
        }
    }

    let batch_count = ready.len().div_ceil(BATCH_LIMIT).max(1);
    let batch_progress = Progress::new("Buat item", batch_count, show_progress);

    for chunk in ready.chunks(BATCH_LIMIT) {
        let items: Vec<NewItem> = chunk
            .iter()
            .map(|(i, token)| NewItem {
                file_name: file_name_of(&plan[*i].path),
                upload_token: token.clone(),
                description: plan[*i].description.clone(),
            })
            .collect();

        match api.batch_create(album.as_ref().map(|a| a.id.as_str()), &items) {
            Ok(results) => {
                for (k, (i, _)) in chunk.iter().enumerate() {
                    match results.get(k) {
                        Some(r) if r.ok => {
                            let id = r.media_item_id.clone().unwrap_or_default();
                            media_ids[*i] = Some(id.clone());
                            state.insert(
                                plan[*i].hash.clone(),
                                Item {
                                    path: plan[*i].rel.clone(),
                                    size: plan[*i].size,
                                    mtime: mtime_of(&plan[*i].path),
                                    media_item_id: id,
                                    uploaded_at: chrono::Utc::now().to_rfc3339(),
                                },
                            );
                        }
                        Some(r) => errors[*i] = Some(r.message.clone()),
                        None => errors[*i] = Some("hasil batch tidak lengkap".to_string()),
                    }
                }
                upload_state::save(state_path, &state)?;
            }
            Err(e) => {
                for (i, _) in chunk {
                    errors[*i] = Some(e.to_string());
                }
            }
        }
        batch_progress.inc(&format!("{} item", chunk.len()));
    }
    batch_progress.finish();

    Ok(build_entries(plan, &media_ids, &errors, album.as_ref()))
}

fn build_entries(
    plan: &[PlanItem],
    media_ids: &[Option<String>],
    errors: &[Option<String>],
    album: Option<&AlbumInfo>,
) -> Vec<UploadEntry> {
    plan.iter()
        .enumerate()
        .map(|(i, p)| {
            let (action, message, media_item_id) = if let Some(reason) = &p.skip {
                ("skip".to_string(), Some(reason.clone()), None)
            } else if let Some(e) = &errors[i] {
                ("error".to_string(), Some(e.clone()), None)
            } else {
                ("uploaded".to_string(), None, media_ids[i].clone())
            };
            UploadEntry {
                path: p.rel.clone(),
                size: p.size,
                mime: p.mime.clone(),
                action,
                media_item_id,
                album: album.map(|a| a.title.clone()),
                message,
            }
        })
        .collect()
}

fn upload_all(
    api: &dyn PhotosApi,
    plan: &[PlanItem],
    pending: &[usize],
    opts: &UploadOptions,
    progress: &Progress,
) -> Vec<Option<Result<String, ApiError>>> {
    let results: Mutex<Vec<Option<Result<String, ApiError>>>> =
        Mutex::new((0..plan.len()).map(|_| None).collect());
    let next = AtomicUsize::new(0);
    let workers = opts.concurrency.max(1).min(pending.len().max(1));

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let k = next.fetch_add(1, Ordering::SeqCst);
                    if k >= pending.len() {
                        break;
                    }
                    let i = pending[k];
                    let item = &plan[i];
                    let result = if item.size >= opts.resumable_threshold {
                        api.upload_resumable(&item.path, &item.mime, item.size)
                    } else {
                        match std::fs::read(&item.path) {
                            Ok(bytes) => api.upload_raw(&bytes, &item.mime),
                            Err(e) => Err(ApiError::Transport(e.to_string())),
                        }
                    };
                    results.lock().unwrap()[i] = Some(result);
                    progress.inc(&item.rel);
                }
            });
        }
    });

    results.into_inner().unwrap()
}

fn ensure_album(api: &dyn PhotosApi, title: &str) -> Result<AlbumInfo, ApiError> {
    for album in api.list_albums()? {
        if album.title == title {
            return Ok(album);
        }
    }
    api.create_album(title)
}

fn hash_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn mtime_of(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photos_client::BatchResult;
    use std::sync::Mutex;

    struct FakeApi {
        uploads: Mutex<Vec<String>>,
        created_albums: Mutex<Vec<String>>,
        existing_albums: Mutex<Vec<AlbumInfo>>,
    }

    impl FakeApi {
        fn new() -> Self {
            Self {
                uploads: Mutex::new(Vec::new()),
                created_albums: Mutex::new(Vec::new()),
                existing_albums: Mutex::new(Vec::new()),
            }
        }
    }

    impl PhotosApi for FakeApi {
        fn upload_raw(&self, bytes: &[u8], mime: &str) -> Result<String, ApiError> {
            self.uploads
                .lock()
                .unwrap()
                .push(format!("{mime}:{}", bytes.len()));
            Ok(format!("token-{}", bytes.len()))
        }
        fn upload_resumable(&self, _p: &Path, mime: &str, size: u64) -> Result<String, ApiError> {
            self.uploads
                .lock()
                .unwrap()
                .push(format!("resumable:{mime}:{size}"));
            Ok("token-resumable".to_string())
        }
        fn batch_create(
            &self,
            _album_id: Option<&str>,
            items: &[NewItem],
        ) -> Result<Vec<BatchResult>, ApiError> {
            Ok(items
                .iter()
                .map(|i| BatchResult {
                    media_item_id: Some(format!("m-{}", i.file_name)),
                    ok: true,
                    message: String::new(),
                })
                .collect())
        }
        fn list_albums(&self) -> Result<Vec<AlbumInfo>, ApiError> {
            Ok(self.existing_albums.lock().unwrap().clone())
        }
        fn create_album(&self, title: &str) -> Result<AlbumInfo, ApiError> {
            self.created_albums.lock().unwrap().push(title.to_string());
            Ok(AlbumInfo {
                id: format!("album-{title}"),
                title: title.to_string(),
            })
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gpmfix-upload-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(dir: &Path, name: &str, contents: &[u8]) -> MediaFile {
        let path = dir.join(name);
        std::fs::write(&path, contents).unwrap();
        MediaFile {
            path,
            kind: if name.ends_with(".mp4") {
                Kind::Video
            } else {
                Kind::Photo
            },
        }
    }

    fn opts() -> UploadOptions {
        UploadOptions {
            concurrency: 2,
            resumable_threshold: 1024 * 1024,
            force: false,
            album: None,
            max_retries: 0,
        }
    }

    #[test]
    fn uploads_and_records_state_then_skips() {
        let dir = temp_dir("basic");
        let files = vec![
            write_file(&dir, "a.jpg", b"aaa"),
            write_file(&dir, "b.mp4", b"bbbb"),
        ];
        let state_path = dir.join(".state.json");
        let api = FakeApi::new();

        let state = upload_state::load(&state_path).unwrap();
        let plan = build_plan(&files, &dir, &state, false, false).unwrap();
        assert_eq!(plan.len(), 2);
        assert!(plan.iter().all(|p| p.skip.is_none()));

        let entries = execute(&api, &plan, &opts(), &state_path, false).unwrap();
        assert!(entries.iter().all(|e| e.action == "uploaded"));
        assert_eq!(api.uploads.lock().unwrap().len(), 2);

        // Run kedua: harus ter-skip oleh state.
        let state2 = upload_state::load(&state_path).unwrap();
        let plan2 = build_plan(&files, &dir, &state2, false, false).unwrap();
        assert!(plan2.iter().all(|p| p.skip.is_some()));

        // --force mengabaikan state.
        let plan3 = build_plan(&files, &dir, &state2, true, false).unwrap();
        assert!(plan3.iter().all(|p| p.skip.is_none()));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn album_created_when_missing() {
        let dir = temp_dir("album");
        let files = vec![write_file(&dir, "a.jpg", b"x")];
        let state_path = dir.join(".state.json");
        let api = FakeApi::new();

        let mut o = opts();
        o.album = Some("Trip".to_string());
        let plan = build_plan(
            &files,
            &dir,
            &upload_state::load(&state_path).unwrap(),
            false,
            false,
        )
        .unwrap();
        execute(&api, &plan, &o, &state_path, false).unwrap();

        assert_eq!(
            api.created_albums.lock().unwrap().as_slice(),
            &["Trip".to_string()]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn existing_album_is_reused() {
        let dir = temp_dir("album2");
        let files = vec![write_file(&dir, "a.jpg", b"x")];
        let state_path = dir.join(".state.json");
        let api = FakeApi::new();
        api.existing_albums.lock().unwrap().push(AlbumInfo {
            id: "existing".into(),
            title: "Trip".into(),
        });

        let mut o = opts();
        o.album = Some("Trip".to_string());
        let plan = build_plan(
            &files,
            &dir,
            &upload_state::load(&state_path).unwrap(),
            false,
            false,
        )
        .unwrap();
        execute(&api, &plan, &o, &state_path, false).unwrap();

        assert!(api.created_albums.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
