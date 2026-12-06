use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

/// Fix the date/GPS metadata of photos & videos, then upload them to Google Photos.
#[derive(Parser, Debug)]
#[command(name = "gpmfix", version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    /// `fix` arguments (used when no subcommand is given, so `gpmfix DIR` still works).
    #[command(flatten)]
    pub fix: FixArgs,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Fix the original DateTime & GPS of photos/videos (default).
    Fix(FixArgs),
    /// Upload photos/videos to Google Photos.
    Upload(UploadArgs),
    /// Manage OAuth authentication for Google Photos.
    Auth(AuthArgs),
}

/// Arguments for the `fix` subcommand.
#[derive(Args, Debug, Clone)]
pub struct FixArgs {
    /// Target folder to scan.
    #[arg(default_value = ".")]
    pub dir: PathBuf,

    /// Recurse into subfolders.
    #[arg(short, long)]
    pub recursive: bool,

    /// Actually write to files (default: dry-run / report only).
    #[arg(long)]
    pub apply: bool,

    /// Backup folder. Default: <DIR>/_gpmfix_backup_<timestamp>.
    #[arg(long, value_name = "PATH")]
    pub backup_dir: Option<PathBuf>,

    /// Disable the automatic backup before writing (risky).
    #[arg(long)]
    pub no_backup: bool,

    /// Timezone offset used to interpret file names, e.g. +07:00.
    /// Default: the system timezone offset.
    #[arg(long, value_name = "+HH:MM")]
    pub tz_offset: Option<String>,

    /// Rewrite DateTimeOriginal even if it already exists.
    #[arg(long)]
    pub overwrite_datetime: bool,

    /// Overwrite existing GPS tags.
    #[arg(long)]
    pub overwrite_gps: bool,

    /// Override the image extension list (comma-separated), e.g. "jpg,png".
    #[arg(long, value_name = "csv")]
    pub ext_images: Option<String>,

    /// Override the video extension list (comma-separated), e.g. "mp4,mov".
    #[arg(long, value_name = "csv")]
    pub ext_videos: Option<String>,

    /// Write a summary of the results (JSON) to a file.
    #[arg(long, value_name = "FILE")]
    pub report: Option<PathBuf>,

    /// Verbosity level (repeatable: -v, -vv).
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// Hide the per-file table, show only the summary.
    #[arg(short, long)]
    pub quiet: bool,
}

/// OAuth credential/token options, shared by `upload` and `auth`.
#[derive(Args, Debug, Clone, Default)]
pub struct AuthOpts {
    /// JSON config file containing client_id & client_secret.
    #[arg(long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// OAuth token file (default ~/.config/gpmfix/token.json).
    #[arg(long, value_name = "FILE")]
    pub token: Option<PathBuf>,

    /// OAuth client ID (overrides config/env).
    #[arg(long)]
    pub client_id: Option<String>,

    /// OAuth client secret (overrides config/env).
    #[arg(long)]
    pub client_secret: Option<String>,
}

/// Arguments for the `upload` subcommand.
#[derive(Args, Debug)]
pub struct UploadArgs {
    /// Target folder to scan.
    #[arg(default_value = ".")]
    pub dir: PathBuf,

    /// Recurse into subfolders.
    #[arg(short, long)]
    pub recursive: bool,

    /// Actually upload (default: dry-run / report only).
    #[arg(long)]
    pub apply: bool,

    /// Target album name; looked up (app-created album) or created if missing.
    #[arg(long, value_name = "NAME")]
    pub album: Option<String>,

    /// Number of parallel byte uploads.
    #[arg(long, default_value_t = 4)]
    pub concurrency: usize,

    /// Size threshold (MB) for using resumable upload.
    #[arg(long, default_value_t = 50)]
    pub resumable_threshold: u64,

    /// Ignore the state file (re-upload even if already recorded).
    #[arg(long)]
    pub force: bool,

    /// Upload state file. Default: <DIR>/.gpmfix-upload-state.json.
    #[arg(long, value_name = "FILE")]
    pub state: Option<PathBuf>,

    /// Override the image extension list (comma-separated), e.g. "jpg,png".
    #[arg(long, value_name = "csv")]
    pub ext_images: Option<String>,

    /// Override the video extension list (comma-separated), e.g. "mp4,mov".
    #[arg(long, value_name = "csv")]
    pub ext_videos: Option<String>,

    /// Maximum number of retries for retryable errors.
    #[arg(long, default_value_t = 5)]
    pub max_retries: u32,

    /// Write a summary of the results (JSON) to a file.
    #[arg(long, value_name = "FILE")]
    pub report: Option<PathBuf>,

    #[command(flatten)]
    pub auth: AuthOpts,

    /// Verbosity level (repeatable: -v, -vv).
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// Hide the per-file table, show only the summary.
    #[arg(short, long)]
    pub quiet: bool,
}

/// Arguments for the `auth` subcommand.
#[derive(Args, Debug)]
pub struct AuthArgs {
    #[command(subcommand)]
    pub command: AuthCommand,

    #[command(flatten)]
    pub auth: AuthOpts,

    /// Verbosity level.
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,
}

#[derive(Subcommand, Debug)]
pub enum AuthCommand {
    /// Log in via the browser (loopback OAuth).
    Login {
        /// Force a new consent (gets a fresh refresh token).
        #[arg(long)]
        force: bool,
    },
    /// Show token status.
    Status,
    /// Delete the local token.
    Logout,
}
