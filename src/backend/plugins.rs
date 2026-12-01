// src/backend/plugins.rs
// Harici Eklenti (Plugin) Keşfi ve Yürütücüsü: ~/.config/arch-explorer/plugins/<eklenti>/
// plugin.toml veya plugin.json bildirimlerini okur; bağlam menüsü, başlık ve harici paketleri (ör. Theme Creator) destekler.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::backend::commands::{execute_shell_command, CommandResult};

fn default_true() -> bool {
    true
}

fn default_icon() -> String {
    "plugin".to_string()
}

fn default_version() -> String {
    "0.1.0".to_string()
}

fn default_kind() -> String {
    "action".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub exec: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    #[serde(default = "default_true")]
    pub supports_files: bool,
    #[serde(default = "default_true")]
    pub supports_dirs: bool,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default = "default_true")]
    pub show_in_context_menu: bool,
    #[serde(default)]
    pub terminal: bool,
}

#[derive(Debug, Clone)]
pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    pub dir: String,
    pub manifest_path: String,
    pub enabled: bool,
}

pub fn plugins_root_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("plugins")
}

pub fn themes_root_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("themes")
}

fn disabled_plugins_file(root: &Path) -> PathBuf {
    root.join(".disabled_plugins.json")
}

fn load_disabled_set(disabled_file: &Path) -> HashSet<String> {
    let Ok(raw) = std::fs::read_to_string(disabled_file) else {
        return HashSet::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

fn save_disabled_set(disabled_file: &Path, set: &HashSet<String>) -> Result<(), String> {
    if let Some(parent) = disabled_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut items: Vec<String> = set.iter().cloned().collect();
    items.sort();
    let json = serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?;
    std::fs::write(disabled_file, json).map_err(|e| e.to_string())
}

pub fn discover_plugins() -> Vec<LoadedPlugin> {
    let root = plugins_root_dir();
    discover_plugins_in(&root, &disabled_plugins_file(&root))
}

pub fn discover_plugins_in(root: &Path, disabled_file: &Path) -> Vec<LoadedPlugin> {
    let Ok(rd) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let disabled = load_disabled_set(disabled_file);
    let mut plugins = Vec::new();

    for entry in rd.flatten() {
        let dir_path = entry.path();
        if !dir_path.is_dir() {
            continue;
        }
        let Some(folder_name) = dir_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if folder_name.starts_with('.') {
            continue;
        }

        let toml_path = dir_path.join("plugin.toml");
        let json_path = dir_path.join("plugin.json");

        let (manifest_opt, manifest_path) = if toml_path.exists() {
            let parsed = std::fs::read_to_string(&toml_path)
                .ok()
                .and_then(|raw| toml::from_str::<PluginManifest>(&raw).ok());
            (parsed, toml_path)
        } else if json_path.exists() {
            let parsed = std::fs::read_to_string(&json_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<PluginManifest>(&raw).ok());
            (parsed, json_path)
        } else {
            continue;
        };

        let Some(mut manifest) = manifest_opt else {
            continue;
        };

        if manifest.id.trim().is_empty() {
            manifest.id = folder_name.to_string();
        }
        if manifest.exec.trim().is_empty() {
            manifest.exec = auto_detect_entrypoint(&dir_path);
        }
        if manifest.exec.trim().is_empty() {
            continue;
        }

        let enabled = !disabled.contains(&manifest.id);
        plugins.push(LoadedPlugin {
            manifest,
            dir: dir_path.to_string_lossy().to_string(),
            manifest_path: manifest_path.to_string_lossy().to_string(),
            enabled,
        });
    }

    plugins.sort_by(|a, b| a.manifest.name.to_lowercase().cmp(&b.manifest.name.to_lowercase()));
    plugins
}

fn auto_detect_entrypoint(dir: &Path) -> String {
    if dir.join("run.sh").exists() {
        "sh ./run.sh".into()
    } else if dir.join("plugin.sh").exists() {
        "sh ./plugin.sh".into()
    } else if dir.join("main.py").exists() {
        "python3 ./main.py".into()
    } else if dir.join("init.lua").exists() {
        "lua ./init.lua".into()
    } else {
        String::new()
    }
}

pub fn set_plugin_enabled(id: &str, enabled: bool) -> Result<(), String> {
    let root = plugins_root_dir();
    set_plugin_enabled_in(&disabled_plugins_file(&root), id, enabled)
}

pub fn set_plugin_enabled_in(disabled_file: &Path, id: &str, enabled: bool) -> Result<(), String> {
    let mut disabled = load_disabled_set(disabled_file);
    if enabled {
        disabled.remove(id);
    } else {
        disabled.insert(id.to_string());
    }
    save_disabled_set(disabled_file, &disabled)
}

pub fn plugin_matches_target(plugin: &LoadedPlugin, is_dir: bool, ext: &str) -> bool {
    if !plugin.enabled || !plugin.manifest.show_in_context_menu {
        return false;
    }
    if is_dir {
        return plugin.manifest.supports_dirs;
    }
    if !plugin.manifest.supports_files {
        return false;
    }
    if plugin.manifest.extensions.is_empty() {
        return true;
    }
    let clean_ext = ext.trim_start_matches('.').to_lowercase();
    plugin
        .manifest
        .extensions
        .iter()
        .any(|allowed| allowed.trim_start_matches('.').eq_ignore_ascii_case(&clean_ext))
}

fn shell_escape_arg(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

pub fn run_plugin(
    plugin: &LoadedPlugin,
    selected_paths: &[String],
    current_dir: &str,
) -> Result<CommandResult, String> {
    let primary = selected_paths
        .first()
        .cloned()
        .unwrap_or_else(|| current_dir.to_string());
    let p = Path::new(&primary);
    let file_name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let dir = if p.is_dir() {
        primary.clone()
    } else {
        p.parent()
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_else(|| current_dir.to_string())
    };
    let joined_selection = selected_paths
        .iter()
        .map(|s| shell_escape_arg(s))
        .collect::<Vec<_>>()
        .join(" ");
    let themes_dir = themes_root_dir().to_string_lossy().to_string();

    let exec = plugin
        .manifest
        .exec
        .replace("{path}", &shell_escape_arg(&primary))
        .replace("{file}", &shell_escape_arg(&file_name))
        .replace("{dir}", &shell_escape_arg(&dir))
        .replace("{selection}", &joined_selection)
        .replace("{plugin_dir}", &shell_escape_arg(&plugin.dir))
        .replace("{themes_dir}", &shell_escape_arg(&themes_dir));

    let joined_env = selected_paths.join("\n");
    let envs = [
        ("AEX_PLUGIN_DIR", plugin.dir.as_str()),
        ("AEX_THEMES_DIR", themes_dir.as_str()),
        ("AEX_CURRENT_DIR", current_dir),
        ("AEX_SELECTED_PATH", primary.as_str()),
        ("AEX_SELECTED_PATHS", joined_env.as_str()),
    ];

    execute_shell_command(&exec, &plugin.dir, plugin.manifest.terminal, &envs)
}

pub fn scaffold_sample_plugin() -> Result<PathBuf, String> {
    scaffold_sample_plugin_in(&plugins_root_dir())
}

pub fn scaffold_sample_plugin_in(root: &Path) -> Result<PathBuf, String> {
    let sample_dir = root.join("sample-theme-starter");
    std::fs::create_dir_all(&sample_dir).map_err(|e| e.to_string())?;

    let toml_content = r#"id = "sample-theme-starter"
name = "Tema Paketi Şablonu Oluşturucu"
version = "0.1.0"
author = "Topluluk / Kullanıcı"
description = "Harici tema paketleri (theme.scss + theme.lua) için örnek şablon oluşturur"
kind = "theme-creator"
exec = "sh ./run.sh"
icon = "plugin"
supports_files = false
supports_dirs = true
show_in_context_menu = true
terminal = false
"#;

    let script_content = r#"#!/bin/sh
TARGET_BASE="${AEX_THEMES_DIR:-$HOME/.config/arch-explorer/themes}"
PACK="$TARGET_BASE/benim-temam"
mkdir -p "$PACK"
if [ ! -f "$PACK/theme.scss" ]; then
  cat > "$PACK/theme.scss" <<'EOF'
$accent: #d97757;
colors {
  accent: $accent;
}
sidebar {
  backdrop-opacity: 0.55;
  show-tags: true;
}
preview {
  backdrop-opacity: 0.58;
}
window {
  text-shadow: true;
}
file-card {
  folder-cover: true;
}
EOF
fi
echo "Hazır şablon konumu: $PACK"
"#;

    std::fs::write(sample_dir.join("plugin.toml"), toml_content).map_err(|e| e.to_string())?;
    std::fs::write(sample_dir.join("run.sh"), script_content).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(
            sample_dir.join("run.sh"),
            std::fs::Permissions::from_mode(0o755),
        );
    }

    Ok(sample_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_discover_filter_toggle_and_run_plugin() {
        let uniq = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("aex_plugins_test_{}", uniq));
        let pdir = root.join("hello-ext");
        std::fs::create_dir_all(&pdir).unwrap();

        std::fs::write(
            pdir.join("plugin.toml"),
            r#"
name = "Hello Filter Plugin"
version = "1.2.0"
kind = "action"
exec = "sh ./run.sh {path}"
extensions = ["png", ".rs"]
supports_dirs = false
supports_files = true
show_in_context_menu = true
"#,
        )
        .unwrap();
        std::fs::write(
            pdir.join("run.sh"),
            "#!/bin/sh\necho -n \"ran:$1:$AEX_CURRENT_DIR\"",
        )
        .unwrap();

        let dis = disabled_plugins_file(&root);
        let found = discover_plugins_in(&root, &dis);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].manifest.id, "hello-ext");
        assert!(plugin_matches_target(&found[0], false, "rs"));
        assert!(plugin_matches_target(&found[0], false, "PNG"));
        assert!(!plugin_matches_target(&found[0], false, "txt"));
        assert!(!plugin_matches_target(&found[0], true, ""));

        let res = run_plugin(&found[0], &["/tmp/foo.rs".into()], "/tmp").unwrap();
        assert!(res.success);
        assert_eq!(res.stdout, "ran:/tmp/foo.rs:/tmp");

        set_plugin_enabled_in(&dis, "hello-ext", false).unwrap();
        let found2 = discover_plugins_in(&root, &dis);
        assert!(!found2[0].enabled);
        assert!(!plugin_matches_target(&found2[0], false, "rs"));

        let sample = scaffold_sample_plugin_in(&root).unwrap();
        assert!(sample.join("plugin.toml").exists());
        assert!(sample.join("run.sh").exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}
