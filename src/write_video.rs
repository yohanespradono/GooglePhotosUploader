use anyhow::{Context, Result, bail};
use chrono::{DateTime, SecondsFormat, Utc};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Menulis metadata video via ffmpeg (remux tanpa re-encode) ke file temporer,
/// lalu mengganti file asli secara atomik.
///
/// `creation_time` ditulis dalam UTC ISO 8601 (`...Z`); `gps` ditulis sebagai
/// atom lokasi ISO 6709 (`+lat+lon/`) bila ada.
pub fn write(
    path: &Path,
    creation_time: DateTime<Utc>,
    gps: Option<(f64, f64, f64)>,
) -> Result<()> {
    let tmp = temp_path(path)?;

    let creation = creation_time.to_rfc3339_opts(SecondsFormat::Secs, true);

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-y")
        .arg("-i")
        .arg(path)
        .arg("-map")
        .arg("0")
        .arg("-c")
        .arg("copy")
        .arg("-metadata")
        .arg(format!("creation_time={creation}"));

    if let Some((lat, lon, _alt)) = gps {
        cmd.arg("-metadata")
            .arg(format!("location={:+.4}{:+.4}/", lat, lon));
    }

    cmd.arg(&tmp);

    let out = cmd
        .output()
        .map_err(|e| anyhow::anyhow!("gagal menjalankan ffmpeg: {e}"))?;

    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("ffmpeg gagal pada {}: {}", path.display(), stderr.trim());
    }

    std::fs::rename(&tmp, path).with_context(|| {
        format!(
            "gagal mengganti file asli dengan hasil remux: {}",
            path.display()
        )
    })?;
    Ok(())
}

fn temp_path(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .context("nama file tidak valid")?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .context("ekstensi file tidak valid (ffmpeg butuh ekstensi container)")?;
    Ok(parent.join(format!(".{stem}.gpmfix-tmp.{ext}")))
}
