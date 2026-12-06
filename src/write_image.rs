use crate::datetime::{fmt_exif_datetime, fmt_offset};
use anyhow::{Result, bail};
use chrono::{FixedOffset, NaiveDateTime};
use std::path::Path;
use std::process::Command;

/// Writes photo metadata via exiftool (in-place, `-overwrite_original`).
///
/// `set_datetime` holds the local time value; `offset` is written as
/// `OffsetTimeOriginal`. GPS is written as absolute values with explicit N/S/E/W refs.
pub fn write(
    path: &Path,
    set_datetime: Option<NaiveDateTime>,
    offset: FixedOffset,
    set_gps: Option<(f64, f64, f64)>,
) -> Result<()> {
    let mut cmd = Command::new("exiftool");
    cmd.arg("-overwrite_original").arg("-P").arg("-q").arg("-q");

    if let Some(dt) = set_datetime {
        let value = fmt_exif_datetime(dt);
        cmd.arg(format!("-DateTimeOriginal={value}"));
        cmd.arg(format!("-OffsetTimeOriginal={}", fmt_offset(offset)));
    }

    if let Some((lat, lon, alt)) = set_gps {
        let lat_ref = if lat < 0.0 { "S" } else { "N" };
        let lon_ref = if lon < 0.0 { "W" } else { "E" };
        cmd.arg(format!("-GPSLatitudeRef={lat_ref}"));
        cmd.arg(format!("-GPSLatitude={}", lat.abs()));
        cmd.arg(format!("-GPSLongitudeRef={lon_ref}"));
        cmd.arg(format!("-GPSLongitude={}", lon.abs()));
        if alt != 0.0 {
            cmd.arg(format!("-GPSAltitude={}", alt.abs()));
            cmd.arg(format!("-GPSAltitudeRef={}", if alt < 0.0 { 1 } else { 0 }));
        }
    }

    cmd.arg(path);

    let out = cmd
        .output()
        .map_err(|e| anyhow::anyhow!("failed to run exiftool: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("exiftool failed on {}: {}", path.display(), stderr.trim());
    }
    Ok(())
}
