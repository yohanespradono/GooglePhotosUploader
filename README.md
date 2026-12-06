# gpmfix

![Rust](https://img.shields.io/badge/rust-1.88%2B-dea584?logo=rust&logoColor=white)
![Platform](https://img.shields.io/badge/platform-linux%20%7C%20macOS%20%7C%20windows-lightgrey)
![Tests](https://img.shields.io/badge/tests-28%20passing-brightgreen)

**Fix the original date/time and GPS of your Google Takeout photos & videos — then upload them to a Google Photos account so they keep the correct timestamp and location.**

`gpmfix` is a Rust command-line tool (CLI) that fixes the **"Original Date Time"** of
your photos and videos and **uploads them to a Google Photos account**. It is useful
when:

- your photos/videos show the **wrong date or time** after re-uploading;
- you want to **move your photo library from one Google account to another** (Google
  Photos has no built-in cross-account transfer);
- you want Google Photos to show the **correct location (GPS)** as well.

It works in two steps:

1. **`fix`** — scan a folder (e.g. a Google Takeout export), find each file's real
   capture time + GPS, and **write it back into the file** (EXIF for photos, QuickTime
   for videos).
2. **`upload`** — **upload** the corrected files to a Google Photos account, optionally
   into an album, with de-duplication and resumable uploads for large videos.

```mermaid
flowchart LR
    A[Google Takeout folder] --> B{gpmfix fix}
    B -->|photo| C[Write EXIF DateTimeOriginal + GPS]
    B -->|video| D[ffmpeg remux creation_time + location]
    C --> E{gpmfix upload}
    D --> E
    E --> F[Google Photos library / album]
```

> **Why is a fix needed?** When you export your library with
> [Google Takeout](https://takeout.google.com/), the capture date often lives only in
> the accompanying JSON sidecar (`photoTakenTime`) or in the file name (e.g.
> `P_20161231_225808_BF.jpg`) — not in the image/video metadata itself. Re-uploaded
> as-is, Google Photos may show the wrong date.

## Table of contents

- [Use cases](#use-cases)
- [Features](#features)
- [Requirements](#requirements)
- [Installation](#installation)
- [Quick start](#quick-start)
- [How the date is determined](#how-the-date-is-determined)
- [Command reference](#command-reference)
  - [`gpmfix fix`](#gpmfix-fix)
  - [`gpmfix upload`](#gpmfix-upload)
  - [`gpmfix auth`](#gpmfix-auth)
- [Upload setup (Google Cloud)](#upload-setup-google-cloud)
- [Configuration](#configuration)
- [How upload works](#how-upload-works)
- [Project structure](#project-structure)
- [Development](#development)
- [Troubleshooting / FAQ](#troubleshooting--faq)
- [Safety](#safety)
- [Limitations & notes](#limitations--notes)
- [Disclaimer](#disclaimer)
- [License](#license)

## Use cases

### 1. Restore the correct date/time after a Google Takeout export

Google Photos sometimes shows the wrong date for files after they are re-uploaded.
Export your library, repair the metadata, and upload it back:

```sh
gpmfix fix    ~/Takeout/Google\ Photos -r --tz-offset +07:00 --apply
gpmfix auth login
gpmfix upload ~/Takeout/Google\ Photos -r --apply
```

### 2. Move photos from one Google account to another

Google Photos has no built-in way to copy a library between accounts, and sharing does
not transfer ownership. The practical route is: export from **account A** with Google
Takeout, repair the metadata locally, then upload to **account B** with `gpmfix`.

```mermaid
flowchart LR
    A[Account A<br/>Google Photos] -->|Google Takeout| B[Folder on your PC]
    B -->|gpmfix fix| C[Corrected files]
    C -->|gpmfix upload| D[Account B<br/>Google Photos]
```

Step by step:

1. On **account A**, request a [Google Takeout](https://takeout.google.com/) export and
   include **Google Photos**. Download and extract the archive(s) to a folder.
2. Repair the metadata — this writes the real capture dates/locations into the files:
   ```sh
   gpmfix fix /path/to/Takeout -r --tz-offset +07:00 --apply
   ```
   (`--tz-offset` is optional; it is only used when a timezone cannot be inferred from
   the file name and sidecar.)
3. Log in as **account B**:
   ```sh
   gpmfix auth login
   ```
4. Upload to **account B** (add `--album "Name"` to collect the files into an album):
   ```sh
   gpmfix upload /path/to/Takeout -r --apply
   ```
5. Repeat step 4 for each Takeout album folder if you want to reproduce the same album
   structure. Files already uploaded are skipped automatically, so re-running is safe.

## Features

- Resolves capture time by priority **EXIF → JSON sidecar → file name**.
- **Automatic timezone inference**: compares the local time in the file name with the
  UTC timestamp in the JSON sidecar to recover the device offset (e.g. `+07:00`).
- Writes **photos** with `exiftool` (`DateTimeOriginal`, `OffsetTimeOriginal`, GPS
  lat/long + refs) and **videos** with `ffmpeg` (`creation_time` UTC + ISO 6709
  `location`) — video remux is stream-copied and written atomically.
- **Dry-run by default**; only writes with `--apply`, and keeps a timestamped backup
  of every original file first.
- Google Photos **upload** with de-duplication (SHA-256 state file), parallel byte
  uploads, serial `batchCreate` batches (≤ 50 items), resumable uploads for large
  files, and exponential backoff for `429`/`5xx`.
- Optional **album** target: finds an app-created album by title or creates it.

## Requirements

- **Rust 1.88+** (the crate uses the 2024 edition).
- **`exiftool`** — to write photo metadata and read existing video metadata.
- **`ffmpeg`** — to write video metadata (only needed for `fix` on videos).

```sh
# Debian / Ubuntu
sudo apt install libimage-exiftool-perl ffmpeg

# macOS (Homebrew)
brew install exiftool ffmpeg
```

## Installation

Build from source:

```sh
git clone https://github.com/<your-username>/GooglePhotosUploader.git
cd GooglePhotosUploader
cargo build --release
# binary at: ./target/release/gpmfix
```

Or install into your Cargo bin directory:

```sh
cargo install --path .
```

## Quick start

```sh
# 1. Preview what would be fixed (dry-run, no changes)
gpmfix fix ~/Takeout/Google\ Photos --tz-offset +07:00

# 2. Apply the fix, with an automatic backup
gpmfix fix ~/Takeout/Google\ Photos -r --tz-offset +07:00 --apply

# 3. (optional) Log in to Google Photos — see "Upload setup" below
gpmfix auth login

# 4. Upload the fixed files into an album
gpmfix upload ~/Takeout/Google\ Photos -r --album "Trip 2016" --apply
```

Example `fix` output:

```text
Mode: APPLY (writing files)
Folder: /photos/2016
Backup: /photos/2016/_gpmfix_backup_20261206-212251

ACTION  TYPE   SOURCE  LOCAL                OFFSET  GPS                 FILE
set     photo  json    2016-12-31 22:58:07  +07:00  -                   P_20161231_225808_BF.jpg
set     photo  json    2020-01-02 03:04:05  +07:00  -6.20880,106.84560  P_20200102_030405_A.jpg

Summary (APPLY): total=2 changed=2 skipped=0 unresolved=0 errors=0
Date sources: json=2
```

<sub>The CLI currently prints its status words in Indonesian; the labels above are
translated to English for readability.</sub>

## How the date is determined

For every file, the capture time is resolved by priority:

| Priority | Source | Applies to |
|---|---|---|
| 1 | EXIF `DateTimeOriginal` | photos |
| 2 | JSON sidecar `photoTakenTime.timestamp` (fallback `creationTime`) | photos & videos |
| 3 | File name pattern `YYYYMMDD[_-]HHMMSS` | photos & videos |

If none match, the file is reported as `unresolved` and left untouched.

### Timezone handling

Google Takeout stores the sidecar timestamp in **UTC** while the file name usually
holds **local** time. `gpmfix` infers the offset from the difference:

```
offset = file_name_local_time − json_utc_time      (rounded to the minute)
```

Example: file name `22:58:08` vs JSON `15:58:07Z` → `+07:00`. If the offset cannot be
inferred, `--tz-offset` is used (default: the system timezone).

- **Photos** are written as **local time + `OffsetTimeOriginal`**.
- **Videos** are written as **UTC** (`2016-12-31T15:58:07Z`).

### Recognised file names

The pattern `YYYYMMDD[_-]HHMMSS` is searched anywhere in the name, e.g.:

- `P_20161231_225808_BF.jpg`
- `IMG_20200101_000000.jpg`, `VID_20210505_235959.mp4`
- `PXL_20211231_120000123.jpg`

Variant suffixes such as `-edited` or `(1)` are ignored.

### GPS

- Source: `geoData.latitude/longitude/altitude` from the JSON sidecar.
- Skipped when `0.0, 0.0` (a common Takeout placeholder).
- Existing GPS is **not** overwritten unless `--overwrite-gps` is passed.

### JSON sidecar lookup

Looked up as `<file>.supplemental-metadata.json`, then `<file>.json`, including the
46-character truncated name variant that Takeout uses for long file names.

## Command reference

```text
gpmfix fix    [DIR] [options]        # fix metadata (default subcommand)
gpmfix upload [DIR] [options]        # upload to Google Photos
gpmfix auth   login|status|logout    # manage OAuth credentials
gpmfix [DIR] [options]               # alias for `gpmfix fix [DIR]`
```

`DIR` defaults to `.`.

### `gpmfix fix`

| Flag | Description |
|---|---|
| `-r, --recursive` | Recurse into subfolders (default: target folder only) |
| `--apply` | Actually write files (default: dry-run) |
| `--backup-dir <PATH>` | Backup location (default `<DIR>/_gpmfix_backup_<timestamp>`) |
| `--no-backup` | Disable automatic backup (risky) |
| `--tz-offset <+HH:MM>` | Offset used when a file name must be interpreted |
| `--overwrite-datetime` | Rewrite even if a date already exists |
| `--overwrite-gps` | Overwrite existing GPS tags |
| `--ext-images <csv>` / `--ext-videos <csv>` | Override the recognised extensions |
| `--report <FILE>` | Write a JSON report of the run |
| `-v, --verbose` / `-q, --quiet` | More / less output |

### `gpmfix upload`

| Flag | Description |
|---|---|
| `-r, --recursive` | Recurse into subfolders |
| `--apply` | Actually upload (default: dry-run) |
| `--album <NAME>` | Target album: find app-created album by title or create it |
| `--concurrency <N>` | Parallel byte uploads (default `4`) |
| `--resumable-threshold <MB>` | Use resumable upload at/above this size (default `50`) |
| `--force` | Ignore the state file and re-upload |
| `--state <FILE>` | State file (default `<DIR>/.gpmfix-upload-state.json`) |
| `--max-retries <N>` | Retries for transient errors (default `5`) |
| `--report <FILE>` | Write a JSON report of the run |
| `--config <FILE>` / `--token <FILE>` | Override config / token paths |
| `--client-id <ID>` / `--client-secret <SECRET>` | Override OAuth credentials |
| `-v, --verbose` / `-q, --quiet` | More / less output |

### `gpmfix auth`

```sh
gpmfix auth login [--force]   # open browser, store refresh token (0600)
gpmfix auth status            # show token/expiry/scope
gpmfix auth logout            # delete the local token
```

## Upload setup (Google Cloud)

Uploading uses the **Google Photos Library API** with OAuth 2.0 (loopback flow), so you
need your own Google Cloud project. This is a one-time setup.

1. Open the [Google Cloud Console](https://console.cloud.google.com/) and create or
   select a project.
2. **APIs & Services → Library** → enable **Photos Library API**.
3. **APIs & Services → OAuth consent screen**:
   - Choose **External**, fill in an app name and support email.
   - Add scopes
     `https://www.googleapis.com/auth/photoslibrary.appendonly` and
     `https://www.googleapis.com/auth/photoslibrary.readonly.appcreateddata`.
   - Under **Test users**, add your own Google account (while the app is unverified).
4. **APIs & Services → Credentials → Create credentials → OAuth client ID**:
   - Application type: **Desktop app**.
   - Copy the generated `client_id` and `client_secret`.
5. Save them to `~/.config/gpmfix/config.json`:

```json
{
  "client_id": "YOUR_ID.apps.googleusercontent.com",
  "client_secret": "YOUR_SECRET"
}
```

Then log in:

```sh
gpmfix auth login
```

> The API is used only to **create** new media items (append-only). It cannot read your
> existing library beyond content it created itself.

## Configuration

| What | Default | Override |
|---|---|---|
| Config file | `~/.config/gpmfix/config.json` | `--config`, `GPMFIX_CONFIG` |
| Token file | `~/.config/gpmfix/token.json` | `--token`, `GPMFIX_TOKEN` |
| Client ID | — | `--client-id`, `GPMFIX_CLIENT_ID`, config file |
| Client secret | — | `--client-secret`, `GPMFIX_CLIENT_SECRET`, config file |

Resolution order: **flag → environment variable → config file**. On Unix the token
file is written with `0600` permissions. `XDG_CONFIG_HOME` is respected.

## How upload works

- **De-duplication** — each file is hashed (SHA-256) and recorded in the state file;
  previously uploaded files are skipped (`--force` to ignore).
- **Concurrency** — bytes are uploaded in parallel (`--concurrency`), then
  `mediaItems:batchCreate` runs **serially** in batches of at most 50 items, as the
  API requires.
- **Large files** — resumable (chunked) upload is used at or above
  `--resumable-threshold` (default 50 MB).
- **Description** — taken from the sidecar JSON `description` field when non-empty
  (truncated to 1000 chars). File names are not used as descriptions.
- **Retries** — `429` (minimum 30 s) and `5xx` are retried with exponential backoff.
- **Progress** — a live progress indicator (hashing, uploading, batch creation) is
  written to **stderr**; suppress it with `--quiet`.
- **API limits** — photos ≤ 200 MB, videos ≤ 20 GB; larger files are skipped with a
  message.

## Project structure

```text
src/
  main.rs            # entry point, dispatches subcommands
  cli.rs             # clap definitions (fix / upload / auth)
  fix.rs             # `fix` orchestration
  scan.rs            # folder traversal + media classification
  sidecar.rs         # Google Takeout JSON sidecar parsing
  exif_read.rs       # read EXIF / video metadata
  filename.rs        # YYYYMMDD[_-]HHMMSS parsing
  datetime.rs        # date resolution + timezone inference
  write_image.rs     # exiftool wrapper
  write_video.rs     # ffmpeg wrapper
  report.rs          # table + JSON reports
  auth_cmd.rs        # `auth` orchestration
  authstore.rs       # credential/token storage
  oauth.rs           # OAuth 2.0 (PKCE) helpers
  auth_server.rs     # loopback redirect server
  photos_client.rs   # Google Photos API client (PhotosApi trait)
  photos_models.rs   # API request/response models
  upload.rs          # upload pipeline
  upload_state.rs    # dedup state manifest
  upload_cmd.rs      # `upload` orchestration
  retry.rs           # backoff/retry policy
  mime.rs            # MIME type mapping
```

## Development

```sh
cargo build            # debug build
cargo test             # run the unit test suite
cargo clippy --all-targets
cargo fmt
```

The upload pipeline is tested against an in-memory `PhotosApi` fake, so
`cargo test` requires no network and no credentials.

## Troubleshooting / FAQ

**"exiftool/ffmpeg not found"**
Install them (see [Requirements](#requirements)). `fix --apply` refuses to run if the
tool it needs is missing.

**Uploads show "unverified app" in the browser**
Expected while your OAuth app is in *Testing* mode. Add your account under
**Test users** on the OAuth consent screen. Publishing to all users requires Google
verification.

**A video has the wrong time after upload**
Videos are written as UTC (`...Z`). If your viewer expects local time, this can look
shifted by your offset. Photos already use local time + `OffsetTimeOriginal`.

**Some files are reported `unresolved`**
No EXIF date, no parseable file name, and no JSON sidecar were found. Rename the file
to include a `YYYYMMDD_HHMMSS` stamp or supply a sidecar, then re-run.

**Re-running `upload` uploads nothing**
That is the de-duplication state working. Use `--force` to re-upload.

## Safety

- **Dry-run is the default.** Nothing is written or uploaded unless you pass `--apply`.
- Before modifying a file, the original is copied to a timestamped backup directory
  (unless `--no-backup`).
- Videos are remuxed to a temporary file and swapped in atomically, so a failed
  `ffmpeg` run cannot corrupt the original.

## Limitations & notes

- Video GPS is written via the QuickTime `location` (ISO 6709) metadata; support in
  third-party viewers varies.
- The same-file name patterns cover common Google Takeout / Pixel / Samsung exports;
  unusual names fall back to `unresolved`.
- The March 2025 Google Photos API changes do **not** affect uploads — the removed
  scopes only covered *reading* a user's library.
- Hashing reads the whole file once; on very large libraries the first `upload` run can
  be I/O heavy.

## Disclaimer

This project is not affiliated with, endorsed by, or sponsored by Google. "Google
Photos" and "Google Takeout" are trademarks of Google LLC. Use at your own risk, and
always keep backups of your originals.

## License

No license has been added yet. Before publishing, add a `LICENSE` file (for example
MIT or Apache-2.0) so others know how they may use the code.
