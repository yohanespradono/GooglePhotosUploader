use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Photo,
    Video,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Photo => "photo",
            Kind::Video => "video",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaFile {
    pub path: PathBuf,
    pub kind: Kind,
}

const DEFAULT_IMAGES: &[&str] = &[
    "jpg", "jpeg", "png", "heic", "heif", "webp", "tif", "tiff", "gif", "bmp", "dng", "cr2", "nef",
    "arw", "orf", "rw2",
];

const DEFAULT_VIDEOS: &[&str] = &[
    "mp4", "mov", "m4v", "avi", "mkv", "3gp", "mpg", "mpeg", "wmv", "flv", "webm", "mts", "m2ts",
];

fn normalize_exts(override_csv: &Option<String>, defaults: &[&str]) -> HashSet<String> {
    match override_csv {
        Some(csv) => csv
            .split(',')
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect(),
        None => defaults.iter().map(|s| s.to_string()).collect(),
    }
}

pub fn image_extensions(override_csv: &Option<String>) -> HashSet<String> {
    normalize_exts(override_csv, DEFAULT_IMAGES)
}

pub fn video_extensions(override_csv: &Option<String>) -> HashSet<String> {
    normalize_exts(override_csv, DEFAULT_VIDEOS)
}

/// Memindai folder untuk file media. Non-rekursif secara default.
pub fn find_media(
    dir: &Path,
    recursive: bool,
    images: &HashSet<String>,
    videos: &HashSet<String>,
) -> Vec<MediaFile> {
    let max_depth = if recursive { usize::MAX } else { 1 };
    let mut out = Vec::new();

    for entry in WalkDir::new(dir)
        .max_depth(max_depth)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                eprintln!("warning: gagal membaca entry: {e}");
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = match path.extension().and_then(|e| e.to_str()) {
            Some(e) => e.to_ascii_lowercase(),
            None => continue,
        };
        let kind = if images.contains(&ext) {
            Kind::Photo
        } else if videos.contains(&ext) {
            Kind::Video
        } else {
            continue;
        };
        out.push(MediaFile {
            path: path.to_path_buf(),
            kind,
        });
    }

    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_csv_overrides() {
        let set = normalize_exts(&Some(" .JPG, png ,,".to_string()), DEFAULT_IMAGES);
        assert!(set.contains("jpg"));
        assert!(set.contains("png"));
        assert!(!set.contains("heic"));
    }
}
