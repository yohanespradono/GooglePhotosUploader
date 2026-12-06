use chrono::{DateTime, Utc};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Data relevan dari sidecar JSON Google Takeout.
#[derive(Debug, Clone, Default)]
pub struct Sidecar {
    /// Instan UTC dari `photoTakenTime.timestamp` (fallback `creationTime.timestamp`).
    pub taken: Option<DateTime<Utc>>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub altitude: Option<f64>,
    /// Deskripsi yang diberikan pengguna (dipakai saat upload).
    pub description: Option<String>,
    /// Path sidecar yang berhasil dibaca (untuk pelaporan).
    pub source_file: Option<PathBuf>,
}

impl Sidecar {
    /// Koordinat (lat, lon, alt) bila valid dan bukan placeholder 0/0.
    pub fn gps(&self) -> Option<(f64, f64, f64)> {
        let lat = self.latitude?;
        let lon = self.longitude?;
        if lat == 0.0 && lon == 0.0 {
            return None;
        }
        Some((lat, lon, self.altitude.unwrap_or(0.0)))
    }
}

/// Mencari dan membaca sidecar untuk `file`.
///
/// Urutan kandidat: `<file>.supplemental-metadata.json`, lalu `<file>.json`.
/// Juga mencoba varian nama terpotong (46 karakter) yang dipakai Takeout untuk
/// nama file panjang.
pub fn find_and_parse(file: &Path) -> Option<Sidecar> {
    for cand in candidates(file) {
        if !cand.is_file() {
            continue;
        }
        let txt = match std::fs::read_to_string(&cand) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let value: Value = match serde_json::from_str(&txt) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let mut side = parse_value(&value);
        side.source_file = Some(cand);
        return Some(side);
    }
    None
}

fn candidates(file: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let name = match file.file_name().and_then(|s| s.to_str()) {
        Some(n) => n,
        None => return out,
    };
    let parent = file.parent().unwrap_or_else(|| Path::new("."));

    let push = |out: &mut Vec<PathBuf>, n: &str| {
        out.push(parent.join(format!("{n}.supplemental-metadata.json")));
        out.push(parent.join(format!("{n}.json")));
    };

    push(&mut out, name);

    // Varian terpotong: Takeout memotong base name menjadi 46 karakter.
    if let (Some(stem), Some(ext)) = (
        file.file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() > 46),
        file.extension().and_then(|s| s.to_str()),
    ) {
        let truncated: String = stem.chars().take(46).collect();
        push(&mut out, &format!("{truncated}.{ext}"));
    }

    out
}

fn parse_value(v: &Value) -> Sidecar {
    let taken =
        timestamp_of(v.get("photoTakenTime")).or_else(|| timestamp_of(v.get("creationTime")));
    let geo = v.get("geoData");
    let num = |key: &str| geo.and_then(|g| g.get(key)).and_then(Value::as_f64);
    Sidecar {
        taken,
        latitude: num("latitude"),
        longitude: num("longitude"),
        altitude: num("altitude"),
        description: v
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_string),
        source_file: None,
    }
}

fn timestamp_of(obj: Option<&Value>) -> Option<DateTime<Utc>> {
    let ts = obj?.get("timestamp")?;
    let secs: i64 = match ts {
        Value::String(s) => s.trim().parse().ok()?,
        Value::Number(n) => n.as_i64()?,
        _ => return None,
    };
    DateTime::from_timestamp(secs, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "title": "P_20161231_225808_BF.jpg",
      "description": "",
      "imageViews": "18",
      "creationTime": { "timestamp": "1514124735", "formatted": "24 Des 2017, 14.12.15 UTC" },
      "photoTakenTime": { "timestamp": "1483199887", "formatted": "31 Des 2016, 15.58.07 UTC" },
      "geoData": { "latitude": 0.0, "longitude": 0.0, "altitude": 0.0 },
      "people": [{ "name": "Yeni Awadipura" }]
    }"#;

    #[test]
    fn parses_photo_taken_time() {
        let v: Value = serde_json::from_str(SAMPLE).unwrap();
        let s = parse_value(&v);
        assert_eq!(s.taken.unwrap().timestamp(), 1483199887);
    }

    #[test]
    fn zero_coordinates_are_treated_as_missing_gps() {
        let v: Value = serde_json::from_str(SAMPLE).unwrap();
        let s = parse_value(&v);
        assert!(s.gps().is_none());
    }

    #[test]
    fn valid_coordinates_are_returned() {
        let txt = r#"{ "photoTakenTime": { "timestamp": "1483199887" },
                       "geoData": { "latitude": -6.2, "longitude": 106.8, "altitude": 12.0 } }"#;
        let v: Value = serde_json::from_str(txt).unwrap();
        let s = parse_value(&v);
        assert_eq!(s.gps(), Some((-6.2, 106.8, 12.0)));
    }

    #[test]
    fn missing_photo_taken_falls_back_to_creation() {
        let txt = r#"{ "creationTime": { "timestamp": 1514124735 } }"#;
        let v: Value = serde_json::from_str(txt).unwrap();
        let s = parse_value(&v);
        assert_eq!(s.taken.unwrap().timestamp(), 1514124735);
    }
}
