use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::config::{IniDoc, LauncherPrefs};

pub struct LaunchPlan {
    pub larp_exe: PathBuf,
    pub working_dir: PathBuf,
    pub args: Vec<String>,
    pub envs: BTreeMap<String, String>,
    pub log_path: PathBuf,
}

impl LaunchPlan {
    pub fn build(prefs: &LauncherPrefs, options_doc: &IniDoc) -> Result<Self, String> {
        let larp_exe = PathBuf::from(prefs.larp_exe.trim());
        if !larp_exe.is_file() {
            return Err(format!("larp.exe not found at '{}'", larp_exe.display()));
        }
        let game_exe = PathBuf::from(prefs.game_exe.trim());
        if !game_exe.is_file() {
            return Err(format!("game_scarlett_master.exe not found at '{}'", game_exe.display()));
        }
        let working_dir = prefs
            .root_path()
            .filter(|p| p.is_dir())
            .or_else(|| larp_exe.parent().and_then(|p| p.parent()).map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));

        let mut args = vec![
            "run".to_owned(),
            game_exe.display().to_string(),
            "--execute".to_owned(),
        ];
        if prefs.console_profile == "series-s" {
            args.push("--console".to_owned());
            args.push("series-s".to_owned());
        } else {
            args.push("--console".to_owned());
            args.push("series-x".to_owned());
        }

        if let Some(sb) = options_doc.get("stream_budget") {
            let sb = sb.trim();
            if !sb.is_empty() && !sb.eq_ignore_ascii_case("default") {
                args.push("--stream-budget".to_owned());
                args.push(sb.to_owned());
            }
        }
        let cb = prefs.cli_card_budget_mb.trim();
        if !cb.is_empty() && !cb.eq_ignore_ascii_case("default") {
            args.push("--card-budget".to_owned());
            args.push(cb.to_owned());
        }
        if prefs.cli_strict {
            args.push("--strict".to_owned());
        }
        if prefs.cli_unimplemented != "trap" {
            args.push("--unimplemented".to_owned());
            args.push(prefs.cli_unimplemented.clone());
        }
        if prefs.skip_intro {
            args.push("--".to_owned());
            args.push("-skipToIIS".to_owned());
        }

        let mut envs = BTreeMap::new();
        let bin_dir = larp_exe.parent().unwrap_or(&working_dir);
        envs.insert("LARP_CACHE_DIR".into(), working_dir.join("cache").display().to_string());
        envs.insert("LARP_DATA_DIR".into(), working_dir.join("data").display().to_string());

        let dlss_dir = bin_dir.join("dlss");
        if dlss_dir.is_dir() {
            envs.insert("LARP_DLSS_PATH".into(), dlss_dir.display().to_string());
        }
        let fsr_dir = bin_dir.join("fsr");
        if fsr_dir.is_dir() {
            envs.insert("LARP_FSR_PATH".into(), fsr_dir.display().to_string());
        }
        let sr_dir = bin_dir.join("shader-replace");
        if sr_dir.is_dir() {
            envs.insert("LARP_SHADER_REPLACE".into(), sr_dir.display().to_string());
        }

        if let Some(fr) = options_doc.get("frame_rate") {
            let fr = fr.trim();
            if !fr.is_empty() && !fr.eq_ignore_ascii_case("default") {
                envs.insert("LARP_FRAME_RATE".into(), fr.to_owned());
            }
        }

        if prefs.custom_res_enabled && prefs.custom_width >= 640 && prefs.custom_height >= 360 {
            envs.insert(
                "LARP_RESOLUTION".into(),
                format!("{}x{}", prefs.custom_width, prefs.custom_height),
            );
        }

        for (k, ov) in &prefs.env_overrides {
            if ov.enabled && !ov.value.trim().is_empty() {
                envs.insert(k.clone(), ov.value.trim().to_owned());
            }
        }

        let log_path = prefs.play_log_path();
        Ok(Self { larp_exe, working_dir, args, envs, log_path })
    }

    pub fn format_command_line(&self) -> String {
        let mut lines = Vec::new();
        for (k, v) in &self.envs {
            lines.push(format!("$env:{k} = \"{}\"", v));
        }
        let quoted_args: Vec<String> = self
            .args
            .iter()
            .map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() })
            .collect();
        lines.push(format!("& \"{}\" {}", self.larp_exe.display(), quoted_args.join(" ")));
        lines.join("\r\n")
    }

    pub fn spawn(&self) -> Result<Child, String> {
        if let Some(parent) = self.log_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create log dir: {e}"))?;
        }
        let stdout_file = File::create(&self.log_path).map_err(|e| format!("create {}: {e}", self.log_path.display()))?;
        let stderr_file = stdout_file
            .try_clone()
            .map_err(|e| format!("clone log handle: {e}"))?;

        let mut cmd = Command::new(&self.larp_exe);
        cmd.current_dir(&self.working_dir)
            .args(&self.args)
            .stdout(Stdio::from(stdout_file))
            .stderr(Stdio::from(stderr_file));

        // Clear inherited LARP_* so only active launcher config applies.
        for (k, _) in std::env::vars_os() {
            let s = k.to_string_lossy();
            if s.starts_with("LARP_") {
                cmd.env_remove(k);
            }
        }
        for (k, v) in &self.envs {
            cmd.env(k, v);
        }

        cmd.spawn().map_err(|e| format!("spawn {}: {e}", self.larp_exe.display()))
    }
}

pub fn read_log_tail(path: &Path, max_bytes: u64) -> String {
    let Ok(mut file) = File::open(path) else {
        return String::new();
    };
    let Ok(meta) = file.metadata() else {
        return String::new();
    };
    let len = meta.len();
    if len > max_bytes {
        let _ = file.seek(SeekFrom::Start(len - max_bytes));
    }
    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&buf).into_owned()
}
