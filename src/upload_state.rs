use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    pub version: u32,
    #[serde(default)]
    pub album: Option<AlbumRef>,
    #[serde(default)]
    pub items: BTreeMap<String, Item>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumRef {
    pub title: String,
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub path: String,
    pub size: u64,
    pub mtime: i64,
    pub media_item_id: String,
    pub uploaded_at: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            version: 1,
            album: None,
            items: BTreeMap::new(),
        }
    }
}

pub fn load(path: &Path) -> Result<State> {
    if !path.is_file() {
        return Ok(State::default());
    }
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read upload state {}", path.display()))?;
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

pub fn save(path: &Path, state: &State) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    let tmp = path.with_extension("tmp");
    let json = serde_json::to_string_pretty(state)?;
    std::fs::write(&tmp, json).with_context(|| format!("failed to write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("failed to replace {}", path.display()))?;
    Ok(())
}

impl State {
    pub fn contains(&self, hash: &str) -> bool {
        self.items.contains_key(hash)
    }

    pub fn insert(&mut self, hash: String, item: Item) {
        self.items.insert(hash, item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let dir = std::env::temp_dir().join(format!("gpmfix-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".gpmfix-upload-state.json");

        let mut state = load(&path).unwrap();
        assert!(!state.contains("h1"));
        state.album = Some(AlbumRef {
            title: "T".into(),
            id: "id".into(),
        });
        state.insert(
            "h1".into(),
            Item {
                path: "a.jpg".into(),
                size: 1,
                mtime: 2,
                media_item_id: "m".into(),
                uploaded_at: "now".into(),
            },
        );
        save(&path, &state).unwrap();

        let loaded = load(&path).unwrap();
        assert!(loaded.contains("h1"));
        assert_eq!(loaded.album.unwrap().id, "id");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_file_is_empty_state() {
        let state = load(Path::new("/nonexistent/gpmfix/none.json")).unwrap();
        assert!(state.items.is_empty());
        assert_eq!(state.version, 1);
    }
}
