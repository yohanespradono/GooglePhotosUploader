# AGENTS.md

Guidance for AI coding agents working in this repository. Read this before making
changes. Keep it up to date when behavior changes.

## What this project is

`gpmfix` is a Rust CLI that fixes the original date/time and GPS metadata of photos
and videos exported from **Google Takeout**, then uploads them to **Google Photos**.
It exists because Takeout often stores the real capture time only in the JSON sidecar
(`photoTakenTime`) or the file name, so re-uploaded media shows the wrong date.

Three subcommands:

- `fix` (default) — resolve the real capture time + GPS and write them back into each
  file's metadata (EXIF for photos, QuickTime for videos).
- `upload` — upload fixed files to the Google Photos Library API, with de-duplication.
- `auth` — manage Google OAuth 2.0 credentials.

Note: CLI help text and most code comments are in **Indonesian**; README is in English.

## Commands (run these; keep them green)

```sh
cargo build                 # debug build
cargo build --release       # release binary at ./target/release/gpmfix
cargo test                  # unit tests (28), no network required
cargo clippy --all-targets  # must be warning-free
cargo fmt                   # run before finishing; `cargo fmt --check` must pass
```

Always run `cargo fmt`, `cargo clippy --all-targets`, and `cargo test` after changes.
Do not add `#[allow(...)]` to silence clippy without a strong reason.

### Manual smoke tests

```sh
cargo run -- fix    <DIR> -r --tz-offset +07:00           # dry-run
cargo run -- upload <DIR> -r                              # dry-run
cargo run -- auth status
```

## Runtime requirements

The binary shells out to external tools; they are **not** Rust dependencies:

- **`exiftool`** — write photo metadata, read existing video metadata.
- **`ffmpeg`** — write video metadata (remux, stream copy).

`fix --apply` refuses to run if the tool it needs is missing. `upload` needs neither.

## Toolchain

- Rust **1.88+**, edition **2024**. The code relies on edition-2024 features:
  let-chains (`if let ... && ...`), `usize::is_multiple_of`, `usize::div_ceil`.
- Dependencies (see `Cargo.toml`): `clap` (derive), `anyhow`, `chrono`, `serde` /
  `serde_json`, `regex`, `walkdir`, `kamadak-exif`, `ureq` (v2, **`json` feature**),
  `tiny_http`, `webbrowser`, `sha2`, `base64`, `rand`, `mime_guess`, `urlencoding`.

## Architecture

Entry point `src/main.rs` parses `Cli` and dispatches to `fix::run`, `upload_cmd::run`,
or `auth_cmd::run`. `src/lib.rs` lists all modules.

### `fix` path

| Module | Responsibility |
|---|---|
| `scan.rs` | Walk a folder (`walkdir`), classify files as Photo/Video by extension |
| `sidecar.rs` | Find + parse Google Takeout JSON sidecars |
| `filename.rs` | Parse `YYYYMMDD[_-]HHMMSS` from the file name |
| `exif_read.rs` | Read existing EXIF (photos, via `kamadak-exif`) / video metadata (via `exiftool -j`) |
| `datetime.rs` | Resolve the date by priority + infer timezone offset |
| `write_image.rs` | Write EXIF via `exiftool` |
| `write_video.rs` | Write metadata via `ffmpeg` (temp file + atomic rename) |
| `fix.rs` | Orchestrate the above; backups; reporting |
| `report.rs` | stdout tables + JSON reports (both `fix` and `upload`) |
| `progress.rs` | stderr progress indicator (TTY single-line / non-TTY periodic) |
| `tools.rs` | PATH lookup, relative-path helper |

### `upload` path

| Module | Responsibility |
|---|---|
| `photos_client.rs` | `PhotosApi` trait + `UreqPhotosApi` (upload raw/resumable, `batchCreate`, albums) |
| `photos_models.rs` | Serde models for API requests/responses |
| `upload.rs` | Pipeline: hash/dedup → parallel byte upload → serial `batchCreate` |
| `upload_state.rs` | Dedup manifest (SHA-256 → mediaItemId), atomic write |
| `upload_cmd.rs` | Orchestrate upload; dry-run vs `--apply` |
| `retry.rs` | Exponential backoff (`429` ≥ 30 s, `5xx`) |

### `auth` path

| Module | Responsibility |
|---|---|
| `oauth.rs` | OAuth 2.0 authorization-code + PKCE (S256); token exchange/refresh |
| `auth_server.rs` | Loopback redirect server (`tiny_http`) that captures the code |
| `authstore.rs` | Load/save config + token (0600), path resolution, `AuthManager` |
| `auth_cmd.rs` | `login` / `status` / `logout` |

## Domain rules (do not break these silently)

### Date resolution priority

```
EXIF DateTimeOriginal  ->  JSON sidecar photoTakenTime  ->  file name pattern
```

If none match → reported `unresolved`, file left untouched.

### Timezone inference (`datetime.rs`)

- Sidecar timestamps are **UTC**; file names are usually **local**.
- When both exist: `offset = filename_local − json_utc` (rounded to the minute).
  Example: filename `22:58:08` vs JSON `15:58:07Z` → `+07:00`.
- Fallback: `--tz-offset`, else the system timezone (`Local::now().offset().fix()`).
- Validation: offset clamped to −12:00..+14:00; `parse_offset` accepts `+07:00`,
  `-0530`, `7:00`, `Z`.

### Write-back specifics

- **Photos** (`write_image.rs`, exiftool `-overwrite_original -P -q -q`):
  `DateTimeOriginal` as `YYYY:MM:DD HH:MM:SS` (local wall clock), `OffsetTimeOriginal`
  as `+HH:MM`, and GPS as **explicit refs** (`GPSLatitudeRef`/`GPSLongitudeRef`,
  absolute values). NOTE: exiftool's signed-decimal convenience did **not** set the ref
  tags in testing, so refs are set explicitly — do not regress this.
- **Videos** (`write_video.rs`, ffmpeg): `creation_time` in **UTC** (`to_rfc3339_opts(.., true)`),
  GPS as ISO 6709 `location` (`{:+.4}{:+.4}/`). Metadata flags are passed as **two
  argv entries** (`-metadata` then `creation_time=...`); `-metadata=key=value` is
  rejected by ffmpeg. Output goes to a temp file, then `fs::rename` over the original.

### Sidecar + GPS rules

- Sidecar lookup: `<file>.supplemental-metadata.json`, then `<file>.json`, plus the
  46-char truncated-name variant Takeout uses.
- GPS source: `geoData.latitude/longitude/altitude`; skip when `0.0, 0.0`; never
  overwrite existing GPS unless `--overwrite-gps`.

## Upload subsystem rules

- **Scopes**: `photoslibrary.appendonly` + `photoslibrary.readonly.appcreateddata`
  (the latter is needed to find app-created albums by title). Defined in `oauth.rs`.
- **OAuth**: loopback flow with PKCE; `access_type=offline` (+ `prompt=consent` when
  `--force`). Token stored at `~/.config/gpmfix/token.json` with mode `0600`.
- **API constraints** (enforce these): `mediaItems:batchCreate` ≤ **50** items and
  **never in parallel for the same user**; `429` requires a minimum **30 s** delay;
  photo ≤ 200 MB, video ≤ 20 GB.
- **Dedup**: SHA-256 of file content; recorded in the state file. Skip unless `--force`.
- **Resumable upload** (≥ `--resumable-threshold`, default 50 MB): start session with
  `X-Goog-Upload-*` headers, read `X-Goog-Upload-URL` + `X-Goog-Upload-Chunk-Granularity`,
  then chunk at a multiple of the granularity.
- **Ordering**: all byte uploads happen (in parallel) first, then `batchCreate` runs
  serially in batches of ≤ 50, and the state file is saved after each batch.

### Config & environment

| Thing | Default | Overrides |
|---|---|---|
| Config | `~/.config/gpmfix/config.json` (`client_id`, `client_secret`) | `--config`, `GPMFIX_CONFIG` |
| Token | `~/.config/gpmfix/token.json` | `--token`, `GPMFIX_TOKEN` |
| Client ID | — | `--client-id`, `GPMFIX_CLIENT_ID`, config |
| Client secret | — | `--client-secret`, `GPMFIX_CLIENT_SECRET`, config |

Resolution order: flag → env → config file. `XDG_CONFIG_HOME` is respected.

## Conventions & invariants

- **Dry-run by default.** File writes happen only with `--apply`; uploads only with
  `--apply`. Keep dry-run free of network and disk writes.
- **Backups before writes.** `fix --apply` copies originals to a timestamped backup dir
  (unless `--no-backup`). Videos are swapped in atomically.
- **stdout vs stderr.** Reports/tables/JSON go to **stdout**; progress, warnings, and
  errors go to **stderr** (so `--report` JSON stays clean). `--quiet` disables progress.
- **Atomic writes.** Token and state files are written to a temp file then renamed.
- **Errors**: use `anyhow` in orchestration; the API layer uses the custom `ApiError`
  (in `photos_client.rs`) with `retryable()`/`status()` for `retry.rs`.
- Exit code is non-zero when there are per-file errors.

## Testing

- `cargo test` runs 28 unit tests; no network, no credentials, no external tools.
- The upload pipeline is tested against an in-memory `FakeApi` implementing the
  `PhotosApi` trait (in `upload.rs` tests). Add pipeline tests there, not against the
  real API.
- Unit-tested helpers: filename parsing, date resolution/offset inference, sidecar
  parsing, offset parsing, retry backoff, MIME mapping, state round-trip + `0600`
  permissions, OAuth URL/PKCE, query parsing, upload plan/dedup/album logic.
- When adding behavior, add a focused unit test. Do not test against Google's servers.

## Library gotchas (versions are pinned deliberately)

- **ureq 2** requires the `json` feature for `send_json` / `into_json`. API is the
  `Request::set`/`call`/`send_bytes`/`send_string` style (not ureq 3).
- **rand 0.10**: import `rand::RngExt` and use `rand::rng()` + `rng.random::<u8>()`.
- **sha2 0.11**: `finalize()` returns a hybrid array that does **not** implement
  `LowerHex`; format bytes manually (see `hash_file` in `upload.rs`).
- **base64 0.23**: `use base64::Engine;` then
  `base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(..)`.
- **chrono 0.4**: `DateTime::from_timestamp`, `FixedOffset::east_opt` (the non-`_opt`
  constructors are deprecated).
- **tiny_http 0.12**: `Server::http("127.0.0.1:0")`, port via `server_addr().to_ip()`.
- **clap**: `Cli` has a flattened default `FixArgs` plus `Option<Command>` so
  `gpmfix DIR` keeps working as `fix`. Preserve this shape when editing `cli.rs`.

## Safety — never commit these

`.gitignore` already excludes them; keep it that way:

- `/target`
- Personal media (e.g. `Foto dari 2016/`) — **never commit real photos/videos**.
- Runtime artifacts: `.gpmfix-upload-state.json`, `_gpmfix_backup_*/`, `*.tmp`.
- `~/.config/gpmfix/token.json` and `config.json` contain secrets — never add them,
  never log `client_secret` or tokens.

## Feature map — where to change what

- New file-name patterns → `filename.rs`.
- New sidecar fields → `sidecar.rs`.
- Change date priority or timezone logic → `datetime.rs` (+ tests).
- Photo/video metadata write details → `write_image.rs` / `write_video.rs`.
- New CLI flags/subcommands → `cli.rs`, then the relevant `*_cmd.rs` / `fix.rs`.
- Upload API behavior, retries, batching → `upload.rs`, `photos_client.rs`, `retry.rs`.
- Reporting/progress → `report.rs` / `progress.rs`.

## External references

- Upload: https://developers.google.com/photos/library/guides/upload-media
- Resumable upload: https://developers.google.com/photos/library/guides/resumable-uploads
- Scopes: https://developers.google.com/photos/library/guides/authorization
- API updates (Mar 2025; uploads unaffected): https://developers.google.com/photos/support/updates
