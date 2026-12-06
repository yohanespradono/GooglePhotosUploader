use chrono::NaiveDateTime;
use exif::{In, Reader, Tag};
use serde_json::Value;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::process::Command;

/// Metadata already present in the file (used to decide whether a write is needed).
#[derive(Debug, Clone, Default)]
pub struct Existing {
    /// The parsed time value, if any.
    pub datetime: Option<NaiveDateTime>,
    /// Whether the file already has any date metadata.
    pub has_datetime: bool,
    /// Whether the file already has GPS.
    pub has_gps: bool,
}

/// Reads EXIF from a photo (pure Rust via kamadak-exif).
pub fn read_image(path: &Path) -> Existing {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return Existing::default(),
    };
    let mut reader = BufReader::new(&file);
    let exif = match Reader::new().read_from_container(&mut reader) {
        Ok(e) => e,
        Err(_) => return Existing::default(),
    };

    let datetime = [Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::DateTime]
        .iter()
        .find_map(|t| exif.get_field(*t, In::PRIMARY))
        .and_then(|f| parse_exif_datetime(&f.display_value().to_string()));

    let has_gps = exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_some()
        && exif.get_field(Tag::GPSLongitude, In::PRIMARY).is_some();

    Existing {
        has_datetime: datetime.is_some(),
        datetime,
        has_gps,
    }
}

/// Reads video metadata via exiftool (JSON).
pub fn read_video(path: &Path) -> Existing {
    let out = match Command::new("exiftool")
        .arg("-j")
        .arg("-m")
        .arg(path)
        .output()
    {
        Ok(o) => o,
        Err(_) => return Existing::default(),
    };
    if !out.status.success() {
        return Existing::default();
    }
    let value: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(_) => return Existing::default(),
    };
    let obj = match value.get(0).and_then(|x| x.as_object()) {
        Some(o) => o,
        None => return Existing::default(),
    };

    const DT_KEYS: [&str; 6] = [
        "CreateDate",
        "CreationDate",
        "DateTimeOriginal",
        "MediaCreateDate",
        "TrackCreateDate",
        "DateCreated",
    ];
    const GPS_KEYS: [&str; 4] = ["GPSLatitude", "GPSLongitude", "Location", "GPSCoordinates"];

    let mut datetime = None;
    let mut has_datetime = false;
    let mut has_gps = false;
    for (key, val) in obj {
        let short = key.rsplit(':').next().unwrap_or(key);
        if DT_KEYS.contains(&short) {
            has_datetime = true;
            if let Some(dt) = val.as_str().and_then(parse_exif_datetime) {
                datetime = Some(dt);
            }
        }
        if GPS_KEYS.contains(&short) {
            has_gps = true;
        }
    }

    Existing {
        datetime,
        has_datetime,
        has_gps,
    }
}

fn parse_exif_datetime(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim().trim_end_matches('\0').trim();
    NaiveDateTime::parse_from_str(s, "%Y:%m:%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S"))
        .ok()
}
