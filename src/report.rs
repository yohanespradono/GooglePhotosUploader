use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub path: String,
    pub kind: String,
    pub source: String,
    pub datetime_local: Option<String>,
    pub datetime_utc: Option<String>,
    pub offset: String,
    pub gps: Option<String>,
    pub action: String,
    pub messages: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    pub total: usize,
    pub changed: usize,
    pub skipped: usize,
    pub unresolved: usize,
    pub errors: usize,
    pub by_source: Vec<(String, usize)>,
}

impl Summary {
    pub fn compute(entries: &[Entry]) -> Summary {
        let mut s = Summary {
            total: entries.len(),
            ..Default::default()
        };
        let mut by_source: std::collections::BTreeMap<String, usize> = Default::default();
        for e in entries {
            match e.action.as_str() {
                "set" | "would-set" => s.changed += 1,
                "error" => s.errors += 1,
                _ => s.skipped += 1,
            }
            if e.source == "unresolved" {
                s.unresolved += 1;
            }
            *by_source.entry(e.source.clone()).or_default() += 1;
        }
        s.by_source = by_source.into_iter().collect();
        s
    }
}

pub fn print_table(entries: &[Entry]) {
    let headers = ["ACTION", "TYPE", "SOURCE", "LOCAL", "OFFSET", "GPS", "FILE"];
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(entries.len());
    for e in entries {
        let local = e.datetime_local.clone().unwrap_or_else(|| "-".to_string());
        let gps = e.gps.clone().unwrap_or_else(|| "-".to_string());
        rows.push(vec![
            e.action.clone(),
            e.kind.clone(),
            e.source.clone(),
            local,
            e.offset.clone(),
            gps,
            e.path.clone(),
        ]);
    }

    let mut widths: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for row in &rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }

    print_row(&headers.map(String::from), &widths);
    for row in &rows {
        print_row(row, &widths);
    }
}

fn print_row(cells: &[String], widths: &[usize]) {
    let mut line = String::new();
    for (i, cell) in cells.iter().enumerate() {
        if i > 0 {
            line.push_str("  ");
        }
        if i + 1 == cells.len() {
            line.push_str(cell);
        } else {
            line.push_str(&format!("{cell:<width$}", width = widths[i]));
        }
    }
    println!("{line}");
}

pub fn print_summary(s: &Summary, apply: bool) {
    println!();
    println!(
        "Ringkasan ({}): total={} changed={} skipped={} unresolved={} errors={}",
        if apply { "APPLY" } else { "DRY-RUN" },
        s.total,
        s.changed,
        s.skipped,
        s.unresolved,
        s.errors
    );
    if !s.by_source.is_empty() {
        let parts: Vec<String> = s
            .by_source
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        println!("Sumber tanggal: {}", parts.join(", "));
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UploadEntry {
    pub path: String,
    pub size: u64,
    pub mime: String,
    pub action: String,
    pub media_item_id: Option<String>,
    pub album: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct UploadSummary {
    pub total: usize,
    pub uploaded: usize,
    pub skipped: usize,
    pub errors: usize,
    pub bytes_uploaded: u64,
}

impl UploadSummary {
    pub fn compute(entries: &[UploadEntry]) -> UploadSummary {
        let mut s = UploadSummary {
            total: entries.len(),
            ..Default::default()
        };
        for e in entries {
            match e.action.as_str() {
                "uploaded" | "would-upload" => {
                    s.uploaded += 1;
                    s.bytes_uploaded += e.size;
                }
                "error" => s.errors += 1,
                _ => s.skipped += 1,
            }
        }
        s
    }
}

pub fn print_upload_table(entries: &[UploadEntry]) {
    let headers = ["ACTION", "SIZE", "TYPE", "ALBUM", "MEDIA_ID", "FILE"];
    let mut rows: Vec<Vec<String>> = Vec::with_capacity(entries.len());
    for e in entries {
        rows.push(vec![
            e.action.clone(),
            human_size(e.size),
            e.mime.clone(),
            e.album.clone().unwrap_or_else(|| "-".to_string()),
            e.media_item_id.clone().unwrap_or_else(|| "-".to_string()),
            e.path.clone(),
        ]);
    }

    let mut widths: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for row in &rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }

    print_row(&headers.map(String::from), &widths);
    for row in &rows {
        print_row(row, &widths);
    }
}

pub fn print_upload_summary(s: &UploadSummary, apply: bool) {
    println!();
    println!(
        "Ringkasan ({}): total={} uploaded={} skipped={} errors={} bytes={}",
        if apply { "APPLY" } else { "DRY-RUN" },
        s.total,
        s.uploaded,
        s.skipped,
        s.errors,
        human_size(s.bytes_uploaded)
    );
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
