use anyhow::{Result, bail};
use chrono::{DateTime, Duration, FixedOffset, NaiveDateTime, TimeZone, Utc};

/// The source of the resolved date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateSource {
    /// Taken from EXIF `DateTimeOriginal` (photos).
    Exif,
    /// Taken from the JSON sidecar `photoTakenTime`/`creationTime`.
    Json,
    /// Taken from the file name (e.g. `P_20161231_225808`).
    Filename,
    /// No usable source.
    Unresolved,
}

impl DateSource {
    pub fn as_str(self) -> &'static str {
        match self {
            DateSource::Exif => "exif",
            DateSource::Json => "json",
            DateSource::Filename => "filename",
            DateSource::Unresolved => "unresolved",
        }
    }
}

/// The date resolution result for a single file.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub source: DateSource,
    /// Absolute UTC instant (best effort).
    pub instant_utc: Option<DateTime<Utc>>,
    /// Local wall-clock time (naive).
    pub local: Option<NaiveDateTime>,
    /// Offset used to interpret/display the local time.
    pub offset: FixedOffset,
}

/// Determines the original date with priority EXIF -> JSON -> file name.
///
/// * `exif_dt` - local time from EXIF DateTimeOriginal (photos).
/// * `filename_dt` - local time parsed from the file name.
/// * `json_instant` - UTC instant from the JSON sidecar.
/// * `default_offset` - fallback offset when it cannot be inferred.
///
/// The offset is inferred from the difference between `filename_dt` (local) and
/// `json_instant` (UTC) when both are available, so different timezone representations
/// do not corrupt the result.
pub fn resolve(
    exif_dt: Option<NaiveDateTime>,
    filename_dt: Option<NaiveDateTime>,
    json_instant: Option<DateTime<Utc>>,
    default_offset: FixedOffset,
) -> Resolved {
    let inferred = match (filename_dt, json_instant) {
        (Some(f), Some(j)) => Some(infer_offset(f, j)),
        _ => None,
    };
    let offset = inferred.unwrap_or(default_offset);

    if let Some(dt) = exif_dt {
        return Resolved {
            source: DateSource::Exif,
            instant_utc: local_to_utc(dt, offset),
            local: Some(dt),
            offset,
        };
    }

    if let Some(j) = json_instant {
        return Resolved {
            source: DateSource::Json,
            instant_utc: Some(j),
            local: Some(j.with_timezone(&offset).naive_local()),
            offset,
        };
    }

    if let Some(dt) = filename_dt {
        return Resolved {
            source: DateSource::Filename,
            instant_utc: local_to_utc(dt, offset),
            local: Some(dt),
            offset,
        };
    }

    Resolved {
        source: DateSource::Unresolved,
        instant_utc: None,
        local: None,
        offset,
    }
}

/// Computes the offset from the difference between local time (file name) and the
/// UTC instant (JSON), rounded to the nearest minute.
fn infer_offset(filename_local: NaiveDateTime, json_utc: DateTime<Utc>) -> FixedOffset {
    let secs = (filename_local - json_utc.naive_utc()).num_seconds();
    let rounded = ((secs as f64) / 60.0).round() as i64 * 60;
    let clamped = rounded.clamp(-12 * 3600, 14 * 3600) as i32;
    FixedOffset::east_opt(clamped).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap())
}

fn local_to_utc(local: NaiveDateTime, offset: FixedOffset) -> Option<DateTime<Utc>> {
    let naive_utc = local - Duration::seconds(offset.local_minus_utc() as i64);
    Some(Utc.from_utc_datetime(&naive_utc))
}

/// Formats the value for the EXIF tag: `YYYY:MM:DD HH:MM:SS`.
pub fn fmt_exif_datetime(dt: NaiveDateTime) -> String {
    dt.format("%Y:%m:%d %H:%M:%S").to_string()
}

/// Formats the offset as `+HH:MM`.
pub fn fmt_offset(off: FixedOffset) -> String {
    let secs = off.local_minus_utc();
    let sign = if secs < 0 { '-' } else { '+' };
    let a = secs.abs();
    format!("{}{:02}:{:02}", sign, a / 3600, (a % 3600) / 60)
}

/// Parses an offset such as `+07:00`, `-0530`, `07:00`, or `Z`.
pub fn parse_offset(s: &str) -> Result<FixedOffset> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("z") || s.eq_ignore_ascii_case("utc") {
        return Ok(FixedOffset::east_opt(0).unwrap());
    }
    let (sign, rest) = match s.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, s.strip_prefix('+').unwrap_or(s)),
    };
    let (h, m) = if let Some((h, m)) = rest.split_once(':') {
        (h, m)
    } else if rest.len() == 4 {
        (&rest[0..2], &rest[2..4])
    } else if rest.len() == 2 {
        (rest, "0")
    } else {
        bail!("invalid offset format: {s}");
    };
    let hours: i32 = h
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid offset hour: {h}"))?;
    let mins: i32 = m
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid offset minute: {m}"))?;
    if !(0..=23).contains(&hours) || !(0..=59).contains(&mins) {
        bail!("offset out of range: {s}");
    }
    Ok(FixedOffset::east_opt(sign * (hours * 3600 + mins * 60)).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn ndt(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, mi, s)
            .unwrap()
    }

    #[test]
    fn parse_offset_variants() {
        assert_eq!(parse_offset("+07:00").unwrap().local_minus_utc(), 7 * 3600);
        assert_eq!(
            parse_offset("-0530").unwrap().local_minus_utc(),
            -(5 * 3600 + 30 * 60)
        );
        assert_eq!(parse_offset("Z").unwrap().local_minus_utc(), 0);
        assert_eq!(parse_offset("7:00").unwrap().local_minus_utc(), 7 * 3600);
        assert!(parse_offset("abc").is_err());
    }

    #[test]
    fn fmt_offset_roundtrip() {
        assert_eq!(
            fmt_offset(FixedOffset::east_opt(7 * 3600).unwrap()),
            "+07:00"
        );
        assert_eq!(
            fmt_offset(FixedOffset::west_opt(5 * 3600 + 30 * 60).unwrap()),
            "-05:30"
        );
    }

    #[test]
    fn infers_offset_from_filename_and_json() {
        // File name: 2016-12-31 22:58:08 (local), JSON: 1483199887 = 2016-12-31 15:58:07 UTC
        let f = ndt(2016, 12, 31, 22, 58, 8);
        let j = DateTime::from_timestamp(1483199887, 0).unwrap();
        let r = resolve(None, Some(f), Some(j), FixedOffset::east_opt(0).unwrap());
        assert_eq!(r.offset.local_minus_utc(), 7 * 3600);
        assert_eq!(r.source, DateSource::Json);
        // Converted local time = file name (approximately, rounded to the JSON second)
        let local = r.local.unwrap();
        assert_eq!(local.date(), NaiveDate::from_ymd_opt(2016, 12, 31).unwrap());
        assert_eq!(r.instant_utc.unwrap(), j);
    }

    #[test]
    fn exif_has_priority() {
        let exif = ndt(2020, 1, 2, 3, 4, 5);
        let fname = ndt(2016, 12, 31, 22, 58, 8);
        let j = DateTime::from_timestamp(1483199887, 0).unwrap();
        let r = resolve(
            Some(exif),
            Some(fname),
            Some(j),
            FixedOffset::east_opt(0).unwrap(),
        );
        assert_eq!(r.source, DateSource::Exif);
        assert_eq!(r.local.unwrap(), exif);
    }

    #[test]
    fn filename_fallback_when_no_exif_json() {
        let fname = ndt(2016, 12, 31, 22, 58, 8);
        let r = resolve(
            None,
            Some(fname),
            None,
            FixedOffset::east_opt(7 * 3600).unwrap(),
        );
        assert_eq!(r.source, DateSource::Filename);
        assert_eq!(r.local.unwrap(), fname);
        // 22:58:08 WIB = 15:58:08 UTC
        assert_eq!(
            r.instant_utc.unwrap().format("%H:%M:%S").to_string(),
            "15:58:08"
        );
    }

    #[test]
    fn unresolved_when_nothing() {
        let r = resolve(None, None, None, FixedOffset::east_opt(0).unwrap());
        assert_eq!(r.source, DateSource::Unresolved);
        assert!(r.local.is_none());
    }
}
