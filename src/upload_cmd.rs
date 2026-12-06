use crate::authstore::{self, AuthManager};
use crate::cli::UploadArgs;
use crate::photos_client::UreqPhotosApi;
use crate::report::{self, UploadEntry, UploadSummary};
use crate::scan;
use crate::upload::{self, UploadOptions};
use crate::upload_state;
use anyhow::{Context, Result};
use std::sync::Arc;

pub fn run(args: UploadArgs) -> Result<i32> {
    let dir = args
        .dir
        .canonicalize()
        .with_context(|| format!("folder tidak ditemukan: {}", args.dir.display()))?;

    let images = scan::image_extensions(&args.ext_images);
    let videos = scan::video_extensions(&args.ext_videos);
    let files = scan::find_media(&dir, args.recursive, &images, &videos);

    if files.is_empty() {
        println!("Tidak ada file foto/video di {}", dir.display());
        return Ok(0);
    }

    let state_path = args
        .state
        .clone()
        .unwrap_or_else(|| dir.join(".gpmfix-upload-state.json"));
    let state = upload_state::load(&state_path)?;
    let show_progress = !args.quiet;
    if show_progress {
        eprintln!("Memindai & menghitung hash {} file...", files.len());
    }
    let plan = upload::build_plan(&files, &dir, &state, args.force, show_progress)?;

    let opts = UploadOptions {
        concurrency: args.concurrency.max(1),
        resumable_threshold: args.resumable_threshold.saturating_mul(1024 * 1024),
        force: args.force,
        album: args.album.clone(),
        max_retries: args.max_retries,
    };

    print_header(&args, &dir, &state_path);

    let entries: Vec<UploadEntry> = if args.apply {
        let paths = authstore::resolve_paths(&args.auth);
        let oauth = authstore::resolve_credentials(&args.auth, &paths)?;
        let manager = Arc::new(AuthManager::new(oauth, paths.token.clone())?);
        let api = UreqPhotosApi::new(manager, args.max_retries);
        upload::execute(&api, &plan, &opts, &state_path, show_progress)?
    } else {
        plan.iter()
            .map(|p| UploadEntry {
                path: p.rel.clone(),
                size: p.size,
                mime: p.mime.clone(),
                action: if p.skip.is_some() {
                    "skip".into()
                } else {
                    "would-upload".into()
                },
                media_item_id: None,
                album: args.album.clone(),
                message: p.skip.clone(),
            })
            .collect()
    };

    if !args.quiet {
        report::print_upload_table(&entries);
    }

    for entry in entries.iter().filter(|e| e.action == "error") {
        if let Some(message) = &entry.message {
            eprintln!("error: {}: {message}", entry.path);
        }
    }

    if args.verbose > 0 {
        for entry in &entries {
            if let Some(message) = &entry.message {
                eprintln!("[verbose] {}: {message}", entry.path);
            }
        }
    }

    let summary = UploadSummary::compute(&entries);
    report::print_upload_summary(&summary, args.apply);

    if let Some(report_path) = &args.report {
        std::fs::write(report_path, serde_json::to_string_pretty(&entries)?)
            .with_context(|| format!("gagal menulis report ke {}", report_path.display()))?;
        println!("Report JSON ditulis ke {}", report_path.display());
    }

    Ok(if summary.errors > 0 { 1 } else { 0 })
}

fn print_header(args: &UploadArgs, dir: &std::path::Path, state_path: &std::path::Path) {
    println!(
        "Mode: {}",
        if args.apply {
            "APPLY (mengunggah)"
        } else {
            "DRY-RUN (laporan saja)"
        }
    );
    println!("Folder: {}", dir.display());
    println!("State : {}", state_path.display());
    if let Some(album) = &args.album {
        println!("Album : {album}");
    }
    println!();
}
