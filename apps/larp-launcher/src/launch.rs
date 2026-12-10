//! Starting `larp.exe`: the game as the package's `.bat` launchers start it
//! (`docs/launchers/3-Play-SeriesX-KBM.bat`), and its tools (`nv-profile`,
//! `zip-logs`, `startup-report`), their output streamed to the launcher.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::paths::Paths;

/// The launcher's own choices for a start: environment switches the F10
/// menu has no row for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// `LARP_SKIP_INTRO=1`: straight to the title's menu.
    pub skip_intro: bool,
    /// `LARP_HDR=1`: HDR10 output where Windows has HDR on.
    pub hdr: bool,
}

pub enum Event {
    Line(String),
    Exited(Option<i32>),
}

/// A `larp.exe` the launcher started.
pub struct Running {
    pub what: &'static str,
    pub events: Receiver<Event>,
    child: Arc<Mutex<Child>>,
}

impl Running {
    pub fn kill(&self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
    }
}

fn base(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// The game, with the package's folders as the launchers give them.
pub fn game(
    paths: &Paths,
    game_dir: &Path,
    opts: Options,
    repaint: impl Fn() + Send + Sync + 'static,
) -> std::io::Result<Running> {
    let root = &paths.root;
    for dir in [
        paths.cache_dir(),
        paths.data_dir(),
        paths.logs_dir(),
        root.join("mods"),
    ] {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut cmd = base(&paths.larp_exe());
    // As the launchers do: no inherited LARP_* variable, so that the F10 settings
    // (and this launcher's) are the ones used; `user.env` is the place for others.
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("LARP_")
        {
            cmd.env_remove(k);
        }
    }
    cmd.current_dir(root)
        .arg("run")
        .arg(game_dir.join(crate::paths::GAME_EXE))
        .arg("--execute")
        .env("LARP_GAME_DIR", game_dir)
        .env("LARP_CACHE_DIR", paths.cache_dir())
        .env("LARP_DATA_DIR", paths.data_dir())
        .env("LARP_DLSS_PATH", root.join("bin").join("dlss"))
        .env("LARP_FSR_PATH", root.join("bin").join("fsr"))
        .env(
            "LARP_SHADER_REPLACE",
            root.join("bin").join("shader-replace"),
        )
        .env("LARP_CONTROLS_INI", paths.controls_ini())
        .env("LARP_PRELOAD_THREADS", "high");
    if opts.skip_intro {
        cmd.env("LARP_SKIP_INTRO", "1");
    }
    if opts.hdr {
        cmd.env("LARP_HDR", "1");
    }
    for (k, v) in paths.user_env_vars() {
        cmd.env(k, v);
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let log = paths.logs_dir().join(format!("larp-launcher-{stamp}.log"));
    spawn("game", cmd, Some(&log), repaint)
}

/// `larp.exe` with `args`, in the package folder.
pub fn tool(
    paths: &Paths,
    what: &'static str,
    args: &[&str],
    repaint: impl Fn() + Send + Sync + 'static,
) -> std::io::Result<Running> {
    let mut cmd = base(&paths.larp_exe());
    cmd.current_dir(&paths.root).args(args);
    spawn(what, cmd, None, repaint)
}

/// `larp.exe nv-profile --mb <mb>` (or `--remove`) as Administrator: Windows
/// asks the user. Waits for it to finish.
pub fn nv_profile_elevated(paths: &Paths, args: &str) -> std::io::Result<bool> {
    let exe = paths.larp_exe().display().to_string().replace('\'', "''");
    let script = format!(
        "$p = Start-Process -FilePath '{exe}' -ArgumentList '{args}' -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode"
    );
    let mut cmd = Command::new("powershell.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let status = cmd
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .status()?;
    Ok(status.success())
}

fn pump(
    stream: impl Read + Send + 'static,
    tx: Sender<Event>,
    log: Option<Arc<Mutex<std::fs::File>>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::new();
        while reader.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
            let line = String::from_utf8_lossy(&buf).trim_end().to_owned();
            buf.clear();
            if let Some(f) = &log
                && let Ok(mut f) = f.lock()
            {
                let _ = writeln!(f, "{line}");
            }
            if tx.send(Event::Line(line)).is_err() {
                break;
            }
            repaint();
        }
    });
}

fn spawn(
    what: &'static str,
    mut cmd: Command,
    log: Option<&Path>,
    repaint: impl Fn() + Send + Sync + 'static,
) -> std::io::Result<Running> {
    let mut child = cmd.spawn()?;
    let (tx, rx) = channel();
    let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
    let log = log
        .and_then(|p| std::fs::File::create(p).ok())
        .map(|f| Arc::new(Mutex::new(f)));
    if let Some(out) = child.stdout.take() {
        pump(out, tx.clone(), log.clone(), repaint.clone());
    }
    if let Some(err) = child.stderr.take() {
        pump(err, tx.clone(), log, repaint.clone());
    }
    let child = Arc::new(Mutex::new(child));
    let waiter = child.clone();
    std::thread::spawn(move || {
        loop {
            let done = waiter
                .lock()
                .ok()
                .and_then(|mut c| c.try_wait().ok())
                .flatten();
            if let Some(status) = done {
                // Let the readers hand over the last lines first.
                std::thread::sleep(Duration::from_millis(150));
                let _ = tx.send(Event::Exited(status.code()));
                repaint();
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    Ok(Running {
        what,
        events: rx,
        child,
    })
}
