use chrono::{NaiveDate, NaiveDateTime};
use regex::Regex;
use std::sync::OnceLock;

/// Regex that finds a `YYYYMMDD[_-]HHMMSS` pattern anywhere in the file name.
///
/// Supports common Google Takeout/Pixel prefixes (`P_`, `IMG_`, `VID_`, `PXL_`,
/// `MVIMG_`, `Screenshot_`, ...) as well as names that only contain the digits.
fn pattern() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?P<y>(?:19|20)\d{2})(?P<mo>0[1-9]|1[0-2])(?P<d>0[1-9]|[12]\d|3[01])[_-](?P<h>[01]\d|2[0-3])(?P<mi>[0-5]\d)(?P<s>[0-5]\d)",
        )
        .expect("regex valid")
    })
}

/// Extracts the time from a file name, e.g. `P_20161231_225808_BF.jpg` -> 2016-12-31 22:58:08.
pub fn parse_filename_datetime(name: &str) -> Option<NaiveDateTime> {
    let caps = pattern().captures(name)?;
    let y: i32 = caps.name("y")?.as_str().parse().ok()?;
    let mo: u32 = caps.name("mo")?.as_str().parse().ok()?;
    let d: u32 = caps.name("d")?.as_str().parse().ok()?;
    let h: u32 = caps.name("h")?.as_str().parse().ok()?;
    let mi: u32 = caps.name("mi")?.as_str().parse().ok()?;
    let s: u32 = caps.name("s")?.as_str().parse().ok()?;
    NaiveDate::from_ymd_opt(y, mo, d)?.and_hms_opt(h, mi, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_takeout_pixel_name() {
        let dt = parse_filename_datetime("P_20161231_225808_BF.jpg").unwrap();
        assert_eq!(dt.to_string(), "2016-12-31 22:58:08");
    }

    #[test]
    fn parses_common_prefixes() {
        assert_eq!(
            parse_filename_datetime("IMG_20200101_000000.jpg")
                .unwrap()
                .to_string(),
            "2020-01-01 00:00:00"
        );
        assert_eq!(
            parse_filename_datetime("VID_20210505_235959.mp4")
                .unwrap()
                .to_string(),
            "2021-05-05 23:59:59"
        );
        assert_eq!(
            parse_filename_datetime("PXL_20211231_120000123.jpg")
                .unwrap()
                .to_string(),
            "2021-12-31 12:00:00"
        );
    }

    #[test]
    fn ignores_edited_and_duplicate_suffixes() {
        assert!(parse_filename_datetime("P_20161231_225808_BF-edited.jpg").is_some());
        assert!(parse_filename_datetime("P_20161231_225808_BF(1).jpg").is_some());
    }

    #[test]
    fn rejects_non_matching_names() {
        assert!(parse_filename_datetime("DSC_1234.jpg").is_none());
        assert!(parse_filename_datetime("IMG_99999999_999999.jpg").is_none());
        assert!(parse_filename_datetime("photo.jpg").is_none());
    }
}
