// src/backend/file_tags.rs
// Dosya ve klasörler için kalıcı renk etiketi (red/amber/green/blue/purple/pink)
// ve Yıldız (Starred) yöneticisi. Görselleştirme renkleri aktif SCSS/Lua temasından okunur.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileTagMeta {
    #[serde(default)]
    pub color_tag: Option<String>,
    #[serde(default)]
    pub starred: bool,
}

pub const TAG_NAMES: [&str; 6] = ["red", "amber", "green", "blue", "purple", "pink"];

fn tags_file_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("file_tags.json")
}

static TAGS_STORE: OnceLock<RwLock<HashMap<String, FileTagMeta>>> = OnceLock::new();

fn load_from_disk() -> HashMap<String, FileTagMeta> {
    let p = tags_file_path();
    if !p.exists() {
        return HashMap::new();
    }
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_to_disk(map: &HashMap<String, FileTagMeta>) {
    let p = tags_file_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    if let Ok(json) = serde_json::to_string_pretty(map) {
        std::fs::write(&p, json).ok();
    }
}

fn store() -> &'static RwLock<HashMap<String, FileTagMeta>> {
    TAGS_STORE.get_or_init(|| RwLock::new(load_from_disk()))
}

pub fn get_tag(path: &str) -> Option<FileTagMeta> {
    store().read().ok()?.get(path).cloned()
}

pub fn set_color_tag(path: &str, color: Option<&str>) {
    let normalized = color.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let snap = if let Ok(mut w) = store().write() {
        let entry = w.entry(path.to_string()).or_default();
        entry.color_tag = normalized;
        if entry.color_tag.is_none() && !entry.starred {
            w.remove(path);
        }
        Some(w.clone())
    } else {
        None
    };
    if let Some(s) = snap {
        save_to_disk(&s);
    }
}

pub fn toggle_star(path: &str) -> bool {
    let mut new_state = false;
    let snap = if let Ok(mut w) = store().write() {
        let entry = w.entry(path.to_string()).or_default();
        entry.starred = !entry.starred;
        new_state = entry.starred;
        if entry.color_tag.is_none() && !entry.starred {
            w.remove(path);
        }
        Some(w.clone())
    } else {
        None
    };
    if let Some(s) = snap {
        save_to_disk(&s);
    }
    new_state
}

pub fn has_any_tags() -> bool {
    store().read().ok().map(|m| !m.is_empty()).unwrap_or(false)
}

/// Yıldızlı veya belirli renk etiketine sahip kayıtlı tüm yolları döner.
pub fn paths_matching_tag(tag_filter: &str) -> Vec<String> {
    let want = tag_filter.trim().to_lowercase();
    let Ok(r) = store().read() else { return Vec::new() };
    let mut out: Vec<String> = r
        .iter()
        .filter(|(_, meta)| {
            if want == "starred" {
                meta.starred
            } else {
                meta.color_tag.as_deref() == Some(want.as_str())
            }
        })
        .map(|(p, _)| p.clone())
        .collect();
    out.sort();
    out
}

pub fn tag_label_tr(tag: &str) -> &'static str {
    match tag {
        "starred" => "Yıldızlılar",
        "red"     => "Kırmızı",
        "amber"   => "Kehribar",
        "green"   => "Yeşil",
        "blue"    => "Mavi",
        "purple"  => "Mor",
        "pink"    => "Pembe",
        _         => "Etiket",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_tag_set_star_and_filter() {
        let path = format!(
            "/tmp/aex_tag_test_{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        );
        set_color_tag(&path, Some("purple"));
        let meta = get_tag(&path).expect("tag should exist");
        assert_eq!(meta.color_tag.as_deref(), Some("purple"));
        assert!(!meta.starred);

        let now_starred = toggle_star(&path);
        assert!(now_starred);
        assert!(paths_matching_tag("starred").contains(&path));
        assert!(paths_matching_tag("purple").contains(&path));

        // Cleanup
        set_color_tag(&path, None);
        let unstarred = toggle_star(&path);
        assert!(!unstarred);
        assert!(get_tag(&path).is_none());
    }
}
