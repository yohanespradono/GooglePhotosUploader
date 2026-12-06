use crate::cli::FixArgs;
use crate::datetime;
use crate::exif_read::{self, Existing};
use crate::filename;
use crate::progress::Progress;
use crate::report::{self, Entry, Summary};
use crate::scan::{self, Kind};
use crate::sidecar;
use crate::tools;
use crate::write_image;
use crate::write_video;
use anyhow::{Context, Result};
use chrono::{Local, Offset};
use std::fs;
use std::path::{Path, PathBuf};

pub fn run(cli: FixArgs) -> Result<i32> {
    let dir = cli
        .dir
        .canonicalize()
        .with_context(|| format!("folder tidak ditemukan: {}", cli.dir.display()))?;

    let images = scan::image_extensions(&cli.ext_images);
    let videos = scan::video_extensions(&cli.ext_videos);
    let files = scan::find_media(&dir, cli.recursive, &images, &videos);

    if files.is_empty() {
        println!("Tidak ada file foto/video di {}", dir.display());
        return Ok(0);
    }

    let default_offset = match &cli.tz_offset {
        Some(s) => {
            datetime::parse_offset(s).with_context(|| format!("--tz-offset tidak valid: {s}"))?
        }
        None => Local::now().offset().fix(),
    };

    let has_photos = files.iter().any(|f| f.kind == Kind::Photo);
    let has_videos = files.iter().any(|f| f.kind == Kind::Video);
    let exiftool_ok = tools::has_cmd("exiftool");
    let ffmpeg_ok = tools::has_cmd("ffmpeg");

    if has_photos && !exiftool_ok {
        eprintln!("warning: exiftool tidak ditemukan; metadata foto tidak bisa ditulis.");
    }
    if has_videos && !exiftool_ok {
        eprintln!("warning: exiftool tidak ditemukan; metadata video yang ada tidak bisa dibaca.");
    }
    if has_videos && !ffmpeg_ok {
        eprintln!("warning: ffmpeg tidak ditemukan; metadata video tidak bisa ditulis.");
    }
    if cli.apply && has_photos && !exiftool_ok {
        anyhow::bail!("exiftool wajib untuk --apply pada foto, tetapi tidak ada di PATH");
    }
    if cli.apply && has_videos && !ffmpeg_ok {
        anyhow::bail!("ffmpeg wajib untuk --apply pada video, tetapi tidak ada di PATH");
    }

    let backup_root = setup_backup(&cli, &dir)?;

    print_header(&cli, &dir, backup_root.as_deref());

    let mut entries = Vec::with_capacity(files.len());
    let progress = Progress::new("Proses", files.len(), !cli.quiet);

    for media in &files {
        let mut messages: Vec<String> = Vec::new();

        let existing = match media.kind {
            Kind::Photo => exif_read::read_image(&media.path),
            Kind::Video => {
                if exiftool_ok {
                    exif_read::read_video(&media.path)
                } else {
                    Existing::default()
                }
            }
        };

        let side = sidecar::find_and_parse(&media.path);

        if cli.verbose > 0 {
            let sidecar_note = side
                .as_ref()
                .and_then(|s| s.source_file.as_ref())
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "-".to_string());
            eprintln!(
                "[verbose] {}: existing_dt={} existing_gps={} sidecar={}",
                rel_display(&dir, &media.path),
                existing.has_datetime,
                existing.has_gps,
                sidecar_note
            );
        }
        let fname = media
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let filename_dt = filename::parse_filename_datetime(fname);

        // Prioritas EXIF -> JSON -> nama file. Untuk video, container time tidak
        // dipakai sebagai sumber resolusi (hanya untuk deteksi skip).
        let exif_dt = match media.kind {
            Kind::Photo => existing.datetime,
            Kind::Video => None,
        };
        let json_instant = side.as_ref().and_then(|s| s.taken);

        let resolved = datetime::resolve(exif_dt, filename_dt, json_instant, default_offset);

        let gps = side.as_ref().and_then(|s| s.gps());
        let need_dt =
            resolved.local.is_some() && (cli.overwrite_datetime || !existing.has_datetime);
        let need_gps = gps.is_some() && (cli.overwrite_gps || !existing.has_gps);
        let will_write = need_dt || need_gps;

        let mut action = if !will_write {
            "skip".to_string()
        } else if cli.apply {
            "set".to_string()
        } else {
            "would-set".to_string()
        };

        if will_write && cli.apply {
            if let Err(e) = maybe_backup(backup_root.as_deref(), &dir, &media.path) {
                action = "error".to_string();
                messages.push(format!("backup gagal: {e}"));
            }

            if action != "error" {
                let result = match media.kind {
                    Kind::Photo => write_image::write(
                        &media.path,
                        if need_dt { resolved.local } else { None },
                        resolved.offset,
                        if need_gps { gps } else { None },
                    ),
                    Kind::Video => match resolved.instant_utc {
                        Some(instant) => write_video::write(
                            &media.path,
                            instant,
                            if need_gps { gps } else { None },
                        ),
                        None => Ok(()),
                    },
                };
                if let Err(e) = result {
                    action = "error".to_string();
                    messages.push(format!("{e:#}"));
                }
            }
        }

        entries.push(Entry {
            path: rel_display(&dir, &media.path),
            kind: media.kind.as_str().to_string(),
            source: resolved.source.as_str().to_string(),
            datetime_local: resolved
                .local
                .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()),
            datetime_utc: resolved
                .instant_utc
                .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            offset: datetime::fmt_offset(resolved.offset),
            gps: gps.map(|(lat, lon, _)| format!("{lat:.5},{lon:.5}")),
            action,
            messages,
        });
        progress.inc(&rel_display(&dir, &media.path));
    }
    progress.finish();

    if !cli.quiet {
        report::print_table(&entries);
    }

    for e in entries.iter().filter(|e| e.action == "error") {
        for m in &e.messages {
            eprintln!("error: {}: {m}", e.path);
        }
    }

    let summary = Summary::compute(&entries);
    report::print_summary(&summary, cli.apply);

    if let Some(report_path) = &cli.report {
        let json = serde_json::to_string_pretty(&entries)?;
        fs::write(report_path, json)
            .with_context(|| format!("gagal menulis report ke {}", report_path.display()))?;
        println!("Report JSON ditulis ke {}", report_path.display());
    }

    Ok(if summary.errors > 0 { 1 } else { 0 })
}

fn setup_backup(cli: &FixArgs, dir: &Path) -> Result<Option<PathBuf>> {
    if !cli.apply || cli.no_backup {
        return Ok(None);
    }
    let root = cli.backup_dir.clone().unwrap_or_else(|| {
        dir.join(format!(
            "_gpmfix_backup_{}",
            Local::now().format("%Y%m%d-%H%M%S")
        ))
    });
    fs::create_dir_all(&root)
        .with_context(|| format!("gagal membuat folder backup: {}", root.display()))?;
    Ok(Some(root))
}

fn maybe_backup(backup_root: Option<&Path>, dir: &Path, file: &Path) -> Result<()> {
    match backup_root {
        Some(root) => backup_file(dir, root, file),
        None => Ok(()),
    }
}

fn backup_file(root: &Path, backup_root: &Path, file: &Path) -> Result<()> {
    let rel = tools::relative_to(root, file);
    let dest = backup_root.join(rel);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(file, &dest)
        .with_context(|| format!("gagal menyalin {} ke {}", file.display(), dest.display()))?;
    Ok(())
}

fn rel_display(root: &Path, file: &Path) -> String {
    tools::relative_to(root, file).to_string_lossy().to_string()
}

fn print_header(cli: &FixArgs, dir: &Path, backup_root: Option<&Path>) {
    println!(
        "Mode: {}",
        if cli.apply {
            "APPLY (menulis file)"
        } else {
            "DRY-RUN (laporan saja)"
        }
    );
    println!("Folder: {}", dir.display());
    if let Some(b) = backup_root {
        println!("Backup: {}", b.display());
    }
    println!();
}
