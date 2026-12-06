use anyhow::{Context, Result, bail};
use chrono::{DateTime, SecondsFormat, Utc};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Writes video metadata via ffmpeg (remux without re-encoding) to a temporary file,
/// then atomically replaces the original.
///
/// `creation_time` is written as UTC ISO 8601 (`...Z`); `gps` is written as an
/// ISO 6709 `location` atom (`+lat+lon/`) when present.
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
        .map_err(|e| anyhow::anyhow!("failed to run ffmpeg: {e}"))?;

    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("ffmpeg failed on {}: {}", path.display(), stderr.trim());
    }

    std::fs::rename(&tmp, path).with_context(|| {
        format!(
            "failed to replace the original with the remuxed result: {}",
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
        .context("invalid file name")?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .context("invalid file extension (ffmpeg needs a container extension)")?;
    Ok(parent.join(format!(".{stem}.gpmfix-tmp.{ext}")))
}
