use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

/// Perbaiki metadata tanggal/GPS foto & video, lalu upload ke Google Photos.
#[derive(Parser, Debug)]
#[command(name = "gpmfix", version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Argumen `fix` (dipakai bila tidak ada subcommand, agar `gpmfix DIR` tetap jalan).
    #[command(flatten)]
    pub fix: FixArgs,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Perbaiki Original DateTime & GPS pada foto/video (default).
    Fix(FixArgs),
    /// Upload foto/video ke Google Photos.
    Upload(UploadArgs),
    /// Kelola autentikasi OAuth ke Google Photos.
    Auth(AuthArgs),
}

/// Argumen untuk subcommand `fix`.
#[derive(Args, Debug, Clone)]
pub struct FixArgs {
    /// Folder target yang dipindai.
    #[arg(default_value = ".")]
    pub dir: PathBuf,

    /// Telusuri subfolder secara rekursif.
    #[arg(short, long)]
    pub recursive: bool,

    /// Benar-benar menulis ke file (default: dry-run / hanya melaporkan).
    #[arg(long)]
    pub apply: bool,

    /// Folder backup. Default: <DIR>/_gpmfix_backup_<timestamp>.
    #[arg(long, value_name = "PATH")]
    pub backup_dir: Option<PathBuf>,

    /// Matikan backup otomatis sebelum menulis (berisiko).
    #[arg(long)]
    pub no_backup: bool,

    /// Offset zona waktu untuk menafsirkan nama file, mis. +07:00.
    /// Default: offset zona waktu sistem.
    #[arg(long, value_name = "+HH:MM")]
    pub tz_offset: Option<String>,

    /// Tulis ulang DateTimeOriginal walau sudah ada.
    #[arg(long)]
    pub overwrite_datetime: bool,

    /// Timpa GPS yang sudah ada di file.
    #[arg(long)]
    pub overwrite_gps: bool,

    /// Override daftar ekstensi gambar (dipisah koma), mis. "jpg,png".
    #[arg(long, value_name = "csv")]
    pub ext_images: Option<String>,

    /// Override daftar ekstensi video (dipisah koma), mis. "mp4,mov".
    #[arg(long, value_name = "csv")]
    pub ext_videos: Option<String>,

    /// Tulis ringkasan hasil (JSON) ke file.
    #[arg(long, value_name = "FILE")]
    pub report: Option<PathBuf>,

    /// Tingkat verbosity (bisa diulang: -v, -vv).
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// Sembunyikan tabel per-file, hanya tampilkan ringkasan.
    #[arg(short, long)]
    pub quiet: bool,
}

/// Opsi kredensial/token OAuth, dipakai bersama oleh `upload` dan `auth`.
#[derive(Args, Debug, Clone, Default)]
pub struct AuthOpts {
    /// File config JSON berisi client_id & client_secret.
    #[arg(long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// File token OAuth (default ~/.config/gpmfix/token.json).
    #[arg(long, value_name = "FILE")]
    pub token: Option<PathBuf>,

    /// OAuth client ID (override config/env).
    #[arg(long)]
    pub client_id: Option<String>,

    /// OAuth client secret (override config/env).
    #[arg(long)]
    pub client_secret: Option<String>,
}

/// Argumen untuk subcommand `upload`.
#[derive(Args, Debug)]
pub struct UploadArgs {
    /// Folder target yang dipindai.
    #[arg(default_value = ".")]
    pub dir: PathBuf,

    /// Telusuri subfolder secara rekursif.
    #[arg(short, long)]
    pub recursive: bool,

    /// Benar-benar mengunggah (default: dry-run / hanya melaporkan).
    #[arg(long)]
    pub apply: bool,

    /// Nama album tujuan; dicari (album buatan app) atau dibuat bila belum ada.
    #[arg(long, value_name = "NAME")]
    pub album: Option<String>,

    /// Jumlah upload byte paralel.
    #[arg(long, default_value_t = 4)]
    pub concurrency: usize,

    /// Ambang ukuran (MB) untuk memakai resumable upload.
    #[arg(long, default_value_t = 50)]
    pub resumable_threshold: u64,

    /// Abaikan state (unggah ulang walau sudah tercatat).
    #[arg(long)]
    pub force: bool,

    /// File state upload. Default: <DIR>/.gpmfix-upload-state.json.
    #[arg(long, value_name = "FILE")]
    pub state: Option<PathBuf>,

    /// Override daftar ekstensi gambar (dipisah koma), mis. "jpg,png".
    #[arg(long, value_name = "csv")]
    pub ext_images: Option<String>,

    /// Override daftar ekstensi video (dipisah koma), mis. "mp4,mov".
    #[arg(long, value_name = "csv")]
    pub ext_videos: Option<String>,

    /// Jumlah maksimum percobaan ulang untuk error yang bisa di-retry.
    #[arg(long, default_value_t = 5)]
    pub max_retries: u32,

    /// Tulis ringkasan hasil (JSON) ke file.
    #[arg(long, value_name = "FILE")]
    pub report: Option<PathBuf>,

    #[command(flatten)]
    pub auth: AuthOpts,

    /// Tingkat verbosity (bisa diulang: -v, -vv).
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// Sembunyikan tabel per-file, hanya tampilkan ringkasan.
    #[arg(short, long)]
    pub quiet: bool,
}

/// Argumen untuk subcommand `auth`.
#[derive(Args, Debug)]
pub struct AuthArgs {
    #[command(subcommand)]
    pub command: AuthCommand,

    #[command(flatten)]
    pub auth: AuthOpts,

    /// Tingkat verbosity.
    #[arg(short, long, action = clap::ArgAction::Count)]
    pub verbose: u8,
}

#[derive(Subcommand, Debug)]
pub enum AuthCommand {
    /// Login via browser (loopback OAuth).
    Login {
        /// Paksa consent ulang (dapat refresh token baru).
        #[arg(long)]
        force: bool,
    },
    /// Tampilkan status token.
    Status,
    /// Hapus token lokal.
    Logout,
}
