use std::path::{Path, PathBuf};

/// Checks whether an executable is available on PATH.
pub fn has_cmd(cmd: &str) -> bool {
    let paths = match std::env::var_os("PATH") {
        Some(p) => p,
        None => return false,
    };
    std::env::split_paths(&paths).any(|dir| resolve_in(&dir, cmd))
}

#[cfg(windows)]
fn resolve_in(dir: &Path, cmd: &str) -> bool {
    dir.join(cmd).is_file() || dir.join(format!("{cmd}.exe")).is_file()
}

#[cfg(not(windows))]
fn resolve_in(dir: &Path, cmd: &str) -> bool {
    dir.join(cmd).is_file()
}

/// Path relative to `root` for backups; falls back to the file name.
pub fn relative_to(root: &Path, file: &Path) -> PathBuf {
    file.strip_prefix(root)
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|_| {
            file.file_name()
                .map(PathBuf::from)
                .unwrap_or_else(|| file.to_path_buf())
        })
}
