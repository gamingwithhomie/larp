use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::theme::ThemeMode;

const TITLE_ID: &str = "7952987A";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherPrefs {
    pub theme: ThemeMode,
    pub install_root: String,
    pub larp_exe: String,
    pub game_exe: String,
    pub background_path: String,
    pub console_profile: String,
    pub skip_intro: bool,
    pub close_on_launch: bool,
    pub custom_res_enabled: bool,
    pub custom_width: u32,
    pub custom_height: u32,
    pub cli_card_budget_mb: String,
    pub cli_strict: bool,
    pub cli_unimplemented: String,
    pub env_overrides: BTreeMap<String, EnvOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EnvOverride {
    pub enabled: bool,
    pub value: String,
}

impl Default for LauncherPrefs {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Cream,
            install_root: String::new(),
            larp_exe: String::new(),
            game_exe: String::new(),
            background_path: String::new(),
            console_profile: "series-s".to_owned(),
            skip_intro: true,
            close_on_launch: false,
            custom_res_enabled: false,
            custom_width: 1920,
            custom_height: 1080,
            cli_card_budget_mb: String::new(),
            cli_strict: false,
            cli_unimplemented: "trap".to_owned(),
            env_overrides: BTreeMap::from([(
                "LARP_FRAME_PROFILE".to_owned(),
                EnvOverride { enabled: true, value: "1".to_owned() },
            )]),
        }
    }
}

impl LauncherPrefs {
    pub fn prefs_path() -> PathBuf {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        dir.join("launcher.toml")
    }

    pub fn load_or_detect() -> Self {
        let path = Self::prefs_path();
        let mut prefs = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| toml::from_str::<LauncherPrefs>(&s).ok())
            .unwrap_or_default();
        prefs.env_overrides
            .entry("LARP_FRAME_PROFILE".to_owned())
            .or_insert_with(|| EnvOverride { enabled: true, value: "1".to_owned() });
        prefs.auto_detect_paths();
        prefs
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::prefs_path();
        let text = toml::to_string_pretty(self).map_err(|e| format!("serialize launcher.toml: {e}"))?;
        atomic_write(&path, text.as_bytes())
    }

    pub fn auto_detect_paths(&mut self) {
        if self.install_root.trim().is_empty() {
            if let Some(root) = detect_install_root() {
                self.install_root = root.display().to_string();
            }
        }
        let root = self.root_path();
        if self.larp_exe.trim().is_empty() {
            if let Some(exe) = detect_larp_exe(root.as_deref()) {
                self.larp_exe = exe.display().to_string();
            }
        }
        if self.game_exe.trim().is_empty() {
            if let Some(game) = detect_game_exe(root.as_deref()) {
                self.game_exe = game.display().to_string();
            }
        }
    }

    pub fn root_path(&self) -> Option<PathBuf> {
        let trimmed = self.install_root.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    }

    pub fn options_ini_path(&self) -> PathBuf {
        self.root_path()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("options.ini")
    }

    pub fn settings_ini_path(&self) -> PathBuf {
        let base = if let Some(ov) = self.env_overrides.get("LARP_DATA_DIR").filter(|e| e.enabled && !e.value.trim().is_empty()) {
            PathBuf::from(ov.value.trim())
        } else {
            self.root_path()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("data")
        };
        base.join(TITLE_ID).join("settings.ini")
    }

    pub fn play_log_path(&self) -> PathBuf {
        self.root_path()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("logs")
            .join("play.log")
    }
}

fn detect_install_root() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.to_path_buf());
            if let Some(parent) = dir.parent() {
                candidates.push(parent.to_path_buf());
                if let Some(gp) = parent.parent() {
                    candidates.push(gp.to_path_buf());
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    for c in candidates {
        if c.join("bin").join("larp.exe").is_file() || c.join("options.ini").is_file() || c.join("game-dir.txt").is_file() {
            return Some(c);
        }
    }
    None
}

fn detect_larp_exe(root: Option<&Path>) -> Option<PathBuf> {
    if let Some(r) = root {
        let bin_larp = r.join("bin").join("larp.exe");
        if bin_larp.is_file() {
            return Some(bin_larp);
        }
        let direct = r.join("larp.exe");
        if direct.is_file() {
            return Some(direct);
        }
        let release = r.join("target").join("release").join("larp.exe");
        if release.is_file() {
            return Some(release);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("larp.exe");
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    None
}

fn detect_game_exe(root: Option<&Path>) -> Option<PathBuf> {
    let r = root?;
    let game_dir_txt = r.join("game-dir.txt");
    if let Ok(content) = std::fs::read_to_string(&game_dir_txt) {
        if let Some(first) = content.lines().next().map(str::trim).filter(|s| !s.is_empty()) {
            let candidate = PathBuf::from(first).join("game_scarlett_master.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Comment-preserving INI document supporting both flat (`options.ini`) and sectioned (`settings.ini`) files.
#[derive(Debug, Clone, Default)]
pub struct IniDoc {
    lines: Vec<String>,
}

impl IniDoc {
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn parse(text: &str) -> Self {
        let lines = text.lines().map(str::to_owned).collect();
        Self { lines }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        for line in &self.lines {
            if let Some((k, v)) = parse_kv(line)
                && k.eq_ignore_ascii_case(key)
            {
                return Some(v.to_owned());
            }
        }
        None
    }

    pub fn set(&mut self, section: Option<&str>, key: &str, value: &str) {
        let mut in_target_section = section.is_none();
        let mut insert_after_section: Option<usize> = None;

        for (idx, line) in self.lines.iter_mut().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let sec_name = &trimmed[1..trimmed.len() - 1].trim();
                in_target_section = section.is_none_or(|s| sec_name.eq_ignore_ascii_case(s));
                if in_target_section {
                    insert_after_section = Some(idx);
                }
                continue;
            }
            if let Some((k, _)) = parse_kv(line)
                && k.eq_ignore_ascii_case(key)
            {
                // Preserve any inline comment if present.
                let comment_suffix = extract_inline_comment(line);
                *line = format!("{key} = {value}{comment_suffix}");
                return;
            }
            if in_target_section && !trimmed.is_empty() {
                insert_after_section = Some(idx);
            }
        }

        let new_line = format!("{key} = {value}");
        if let Some(pos) = insert_after_section {
            self.lines.insert(pos + 1, new_line);
        } else {
            if let Some(sec) = section {
                if !self.lines.is_empty() && !self.lines.last().is_some_and(|l| l.is_empty()) {
                    self.lines.push(String::new());
                }
                self.lines.push(format!("[{sec}]"));
            }
            self.lines.push(new_line);
        }
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        let mut out = self.lines.join("\r\n");
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str("\r\n");
        }
        atomic_write(path, out.as_bytes())
    }
}

fn parse_kv(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') || trimmed.starts_with('[') {
        return None;
    }
    let (k, rest) = trimmed.split_once('=')?;
    let val_no_comment = strip_inline_comment(rest).trim();
    Some((k.trim(), val_no_comment))
}

fn strip_inline_comment(s: &str) -> &str {
    let semi = s.find(';');
    let hash = s.find('#');
    match (semi, hash) {
        (Some(a), Some(b)) => &s[..a.min(b)],
        (Some(a), None) | (None, Some(a)) => &s[..a],
        (None, None) => s,
    }
}

fn extract_inline_comment(line: &str) -> String {
    let Some((_, rest)) = line.split_once('=') else {
        return String::new();
    };
    let semi = rest.find(';');
    let hash = rest.find('#');
    let cut = match (semi, hash) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    };
    cut.map(|i| format!(" {}", rest[i..].trim_start())).unwrap_or_default()
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_preserves_comments_and_updates_keys() {
        let raw = "; Header comment\r\n[picture]\r\nresolution = default\r\nframe_rate = 60 ; cap\r\nunknown_key = keep_me\r\n";
        let mut doc = IniDoc::parse(raw);
        doc.set(Some("picture"), "resolution", "1920x1080");
        doc.set(Some("untested"), "water_reflection_res_x", "1024");
        assert_eq!(doc.get("resolution").as_deref(), Some("1920x1080"));
        assert_eq!(doc.get("frame_rate").as_deref(), Some("60"));
        assert_eq!(doc.get("unknown_key").as_deref(), Some("keep_me"));
        assert_eq!(doc.get("water_reflection_res_x").as_deref(), Some("1024"));
        assert!(doc.lines[0].contains("; Header comment"));
        assert!(doc.lines[3].contains("; cap"));
    }
}
