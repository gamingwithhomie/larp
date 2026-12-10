//! The `Larp\` package folder and the files in it, laid out as the release
//! package and its `.bat` launchers have them (`docs/launchers`).

use std::path::{Path, PathBuf};

/// The title's id: its data folder's name under `data\`.
pub const TITLE_DIR: &str = "7952987A";
/// The title's executable in the user's own dump.
pub const GAME_EXE: &str = "game_scarlett_master.exe";

#[derive(Clone, Debug)]
pub struct Paths {
    /// The `Larp\` folder: `bin\larp.exe` under it.
    pub root: PathBuf,
}

/// Whether `dir` is a `Larp\` folder.
pub fn is_root(dir: &Path) -> bool {
    dir.join("bin").join("larp.exe").is_file()
}

/// The `Larp\` folder the launcher is in or beside: its own folder, the
/// one above (when the launcher is in `bin\`), or the working folder.
pub fn find_root() -> Option<PathBuf> {
    let mut places = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::parent)
    {
        places.push(dir.to_path_buf());
        places.extend(dir.parent().map(Path::to_path_buf));
        places.push(dir.join("Larp"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        places.push(cwd.join("Larp"));
        places.push(cwd);
    }
    places.into_iter().find(|p| is_root(p))
}

impl Paths {
    pub fn larp_exe(&self) -> PathBuf {
        self.root.join("bin").join("larp.exe")
    }
    pub fn game_dir_file(&self) -> PathBuf {
        self.root.join("game-dir.txt")
    }
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn title_dir(&self) -> PathBuf {
        self.data_dir().join(TITLE_DIR)
    }
    /// The settings the F10 menu writes, beside the saves.
    pub fn settings_ini(&self) -> PathBuf {
        self.title_dir().join("settings.ini")
    }
    /// The F10 menu's own file, beside `settings.ini`.
    pub fn menu_ini(&self) -> PathBuf {
        self.title_dir().join("menu_style.ini")
    }
    /// The `controls.ini` the launchers name (`LARP_CONTROLS_INI`).
    pub fn controls_ini(&self) -> PathBuf {
        self.root.join("controls.ini")
    }
    pub fn user_env(&self) -> PathBuf {
        self.root.join("user.env")
    }

    /// The game folder `game-dir.txt` names, as the launchers read it.
    pub fn game_dir(&self) -> Option<PathBuf> {
        let text = crate::ini::decode(&std::fs::read(self.game_dir_file()).ok()?);
        let line = text.lines().next()?.trim().replace('"', "");
        let line = line.trim_end_matches(['\\', '/']);
        (!line.is_empty()).then(|| PathBuf::from(line))
    }

    /// Writes `game-dir.txt` as `1-Select-Game-Folder.bat` does (UTF-8, CRLF).
    pub fn set_game_dir(&self, dir: &Path) -> std::io::Result<()> {
        let text = dir.display().to_string();
        std::fs::write(
            self.game_dir_file(),
            format!("{}\r\n", text.trim_end_matches(['\\', '/'])),
        )
    }

    /// `user.env`'s `NAME=value` lines (the launchers apply them last).
    pub fn user_env_vars(&self) -> Vec<(String, String)> {
        let Ok(bytes) = std::fs::read(self.user_env()) else {
            return Vec::new();
        };
        crate::ini::decode(&bytes)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with(['#', ';']))
            .filter_map(|l| {
                let (k, v) = l.split_once('=')?;
                let k = k.trim().trim_start_matches("set ").trim();
                (!k.is_empty()).then(|| (k.to_owned(), v.trim().trim_matches('"').to_owned()))
            })
            .collect()
    }
}

/// Whether `dir` holds the title's executable.
pub fn is_game_dir(dir: &Path) -> bool {
    dir.join(GAME_EXE).is_file()
}

/// Opens a folder or file in the system's file browser.
pub fn reveal(path: &Path) {
    #[cfg(windows)]
    let r = std::process::Command::new("explorer.exe").arg(path).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(path).spawn();
    let _ = r;
}
