use std::path::Path;

/// Determines the MIME type for a file, with overrides for types that
/// `mime_guess` often does not recognize (heic, raw, etc.).
pub fn guess(path: &Path) -> String {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let ext = ext.to_ascii_lowercase();
        let mapped = match ext.as_str() {
            "heic" => Some("image/heic"),
            "heif" => Some("image/heif"),
            "avif" => Some("image/avif"),
            "dng" | "cr2" | "nef" | "arw" | "orf" | "rw2" => Some("image/x-raw"),
            "3gp" => Some("video/3gpp"),
            "3g2" => Some("video/3gpp2"),
            "m2ts" | "mts" => Some("video/mp2t"),
            "mkv" => Some("video/x-matroska"),
            "mov" => Some("video/quicktime"),
            _ => None,
        };
        if let Some(m) = mapped {
            return m.to_string();
        }
    }
    mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_known_types() {
        assert_eq!(guess(Path::new("a.heic")), "image/heic");
        assert_eq!(guess(Path::new("a.MOV")), "video/quicktime");
        assert_eq!(guess(Path::new("a.dng")), "image/x-raw");
    }

    #[test]
    fn falls_back_to_mime_guess() {
        assert_eq!(guess(Path::new("a.jpg")), "image/jpeg");
        assert_eq!(guess(Path::new("a.mp4")), "video/mp4");
    }
}
