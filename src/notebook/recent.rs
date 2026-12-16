use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 8;

fn recent_file_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("mellus").join("recent.json");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".config")
            .join("mellus")
            .join("recent.json");
    }
    PathBuf::from(".mellus-recent.json")
}

pub fn load_recent() -> Vec<PathBuf> {
    let path = recent_file_path();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let parsed: Vec<PathBuf> = serde_json::from_str(&raw).unwrap_or_default();
    parsed.into_iter().filter(|p| p.exists()).collect()
}

pub fn record_recent(notebook_path: &Path) -> Vec<PathBuf> {
    let canonical =
        std::fs::canonicalize(notebook_path).unwrap_or_else(|_| notebook_path.to_path_buf());
    let updated = push_recent(load_recent(), canonical);
    save_recent(&updated);
    updated
}

pub fn push_recent(mut list: Vec<PathBuf>, item: PathBuf) -> Vec<PathBuf> {
    list.retain(|p| p != &item);
    list.insert(0, item);
    list.truncate(MAX_RECENT);
    list
}

fn save_recent(list: &[PathBuf]) {
    let path = recent_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_recent_deduplicates_moves_to_front_and_caps() {
        let mut list = Vec::new();
        for i in 0..10 {
            list = push_recent(list, PathBuf::from(format!("/tmp/nb{i}.ipynb")));
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], PathBuf::from("/tmp/nb9.ipynb"));

        list = push_recent(list, PathBuf::from("/tmp/nb5.ipynb"));
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], PathBuf::from("/tmp/nb5.ipynb"));
        assert_eq!(
            list.iter()
                .filter(|p| *p == &PathBuf::from("/tmp/nb5.ipynb"))
                .count(),
            1
        );
    }
}
