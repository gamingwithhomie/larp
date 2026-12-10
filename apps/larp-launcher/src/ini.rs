//! The three files the F10 menu writes, read and written the way the game
//! does (`larp-hle` `settings::file`, `settings::menu`, `settings::extra`
//! and `modules::gameinput::mouse`), so that a change made here is the
//! change the menu would have made:
//!
//! - `settings.ini`: the title's graphics settings and the layer's own
//!   options, `key = value` under `[picture]`, `[untested]` and `[layer]`,
//!   kept as its lines so that every comment stays.
//! - `menu_style.ini`: the menu's own file (start options, console, look),
//!   plain `key = value` lines the game rewrites sorted.
//! - `controls.ini`: the mouse and keyboard options and key bindings.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use larp_game::settings::{Page, SETTINGS, Setting, When};

/// A file's text as the game reads it: UTF-16 by its byte order mark, else
/// UTF-8 with any byte that is not replaced, without a leading BOM.
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], word: fn([u8; 2]) -> u16| -> String {
        char::decode_utf16(rest.chunks_exact(2).map(|c| word([c[0], c[1]])))
            .map(|c| c.unwrap_or('\u{FFFD}'))
            .collect()
    };
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    match text.strip_prefix('\u{FEFF}') {
        Some(rest) => rest.to_owned(),
        None => text,
    }
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(decode(&bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Writes through a temporary file beside `path`, so that a failed write
/// never leaves half a file for the game to read.
fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("ini.launcher-tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

// ------------------------------------------------------------- settings.ini

/// A line's key and value, if it is a `key = value` line (`settings::file::entry`).
fn entry(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, value) = t.split_once('=')?;
    let value = value.split([';', '#']).next().unwrap_or("");
    Some((key.trim(), value.trim()))
}

fn inline_comment(line: &str) -> Option<&str> {
    let (_, value) = line.split_once('=')?;
    let at = value.find([';', '#'])?;
    Some(value[at..].trim_end())
}

fn section(page: Page) -> &'static str {
    match page {
        Page::Picture => "picture",
        Page::Untested => "untested",
    }
}

/// `settings.ini`, kept as its lines.
pub struct SettingsFile {
    pub path: PathBuf,
    lines: Vec<String>,
    /// Whether the file was there when read.
    pub existed: bool,
}

impl SettingsFile {
    pub fn load(path: PathBuf) -> io::Result<Self> {
        let (text, existed) = match read(&path)? {
            Some(t) => (t, true),
            None => (default_text(), false),
        };
        Ok(Self::parse(path, &text, existed))
    }

    fn parse(path: PathBuf, text: &str, existed: bool) -> Self {
        let lines = text
            .lines()
            .map(|l| {
                match entry(l)
                    .and_then(|(k, _)| larp_game::settings::renamed_key(k).map(|new| (k, new)))
                {
                    // An option's old key is read, and saved again, as its current one (as the game does).
                    Some((old, new)) => l.replacen(old, new, 1),
                    None => l.to_owned(),
                }
            })
            .collect();
        SettingsFile {
            path,
            lines,
            existed,
        }
    }

    /// The value written for `key` (its last line), `None` when absent.
    pub fn raw(&self, key: &str) -> Option<&str> {
        self.lines
            .iter()
            .rev()
            .find_map(|l| entry(l).filter(|(k, _)| *k == key).map(|(_, v)| v))
    }

    /// The index of `setting`'s choice the file picks: `Ok(None)` for
    /// default, `Err(text)` for a value the menu does not offer.
    pub fn choice(&self, setting: &Setting) -> Result<Option<usize>, String> {
        match self.raw(setting.key) {
            None => Ok(None),
            Some(v) if v.is_empty() || v.eq_ignore_ascii_case("default") => Ok(None),
            Some(v) => parse_choice(setting, v)
                .map(Some)
                .ok_or_else(|| v.to_owned()),
        }
    }

    /// `key = value` in its line, else at the end of its section
    /// (`settings::file::File::set`).
    pub fn set(&mut self, key: &str, value: &str, page: Page) {
        let line = format!("{key} = {value}");
        if let Some(i) = self
            .lines
            .iter()
            .rposition(|l| entry(l).is_some_and(|(k, _)| k == key))
        {
            self.lines[i] = match inline_comment(&self.lines[i]) {
                Some(comment) => format!("{line} {comment}"),
                None => line,
            };
            return;
        }
        let header = format!("[{}]", section(page));
        match self.lines.iter().position(|l| l.trim() == header) {
            Some(start) => {
                let end = self.lines[start + 1..]
                    .iter()
                    .position(|l| l.trim().starts_with('['))
                    .map_or(self.lines.len(), |n| start + 1 + n);
                let after = (start + 1..end)
                    .rev()
                    .find(|&i| entry(&self.lines[i]).is_some())
                    .unwrap_or(start);
                self.lines.insert(after + 1, line);
            }
            None => {
                self.lines.push(String::new());
                self.lines.push(header);
                self.lines.push(line);
            }
        }
    }

    /// Sets `setting` to its choice `to`, or default with `None`.
    pub fn set_choice(&mut self, setting: &Setting, to: Option<usize>) {
        let text = to.map_or("default", |i| setting.choices[i].text);
        self.set(setting.key, text, setting.page);
    }

    pub fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        text.push('\n');
        text
    }

    pub fn save(&mut self) -> io::Result<()> {
        write(&self.path, &self.text())?;
        self.existed = true;
        Ok(())
    }
}

/// One of `setting`'s choices by its text or its number (as the game's
/// `settings::parse` takes them: case and spaces aside).
pub fn parse_choice(setting: &Setting, text: &str) -> Option<usize> {
    let norm = |s: &str| s.trim().to_ascii_lowercase().replace(['_', '-'], " ");
    let want = norm(text);
    if let Some(i) = setting.choices.iter().position(|c| norm(c.text) == want) {
        return Some(i);
    }
    let n: f64 = text.trim().trim_end_matches('%').parse().ok()?;
    setting
        .choices
        .iter()
        .position(|c| (c.value - n).abs() < 1e-4)
}

/// The values line of an option's comment (`settings::file::values`).
fn values(setting: &Setting) -> String {
    let mut out = String::from("default");
    for c in setting.choices {
        out.push_str(", ");
        out.push_str(c.text);
    }
    out
}

fn when(when: When) -> String {
    match when {
        When::Now => "Takes effect at once.".into(),
        When::Reset => {
            "Takes effect at once: the title makes its renderer's resources again.".into()
        }
        When::Start(why) => format!("Takes effect at the next start ({why})."),
    }
}

/// A new `settings.ini`, every option at default, commented as the game
/// writes its own (`settings::file::default_text`).
pub fn default_text() -> String {
    let mut out = String::from(
        "; The compatibility layer's settings for this title: the title's graphics settings, which the
; console build has no menu for, and the layer's own options.
;
; `default` leaves the title's own value (the layer's, for one of the layer's options): with every key at
; default this file changes nothing. The menu over the game (F10) and the LarpCity launcher show the same
; options and write each change here, keeping these comments. An environment variable that sets the same
; thing (each option's comment names it) wins over this file. Unknown keys and values not listed are
; reported in the log and ignored.
",
    );
    for page in [Page::Picture, Page::Untested] {
        out.push('\n');
        out.push_str(match page {
            Page::Picture => "; Settings whose effect was read in the title's code.\n",
            Page::Untested => {
                "; Untested: settings the title reads whose effect on this host is not known. Quality levels:\n; low, medium, high, ultra.\n"
            }
        });
        out.push_str(&format!("[{}]\n", section(page)));
        for s in SETTINGS.iter().filter(|s| s.page == page) {
            out.push('\n');
            out.push_str(&format!("; {}. {}\n", s.label, s.about));
            let mut tail = format!("Values: {}. {}", values(s), when(s.when));
            if let Some(var) = s.env {
                tail.push_str(&format!(" {var} wins over it."));
            }
            out.push_str(&format!("; {tail}\n"));
            out.push_str(&format!("{} = default\n", s.key));
        }
    }
    out.push_str(
        "\n; Layer settings read at startup.\n\
         [layer]\n\
         \n\
         ; Pipeline cache folder. Where compiled pipelines (the driver's blobs) and the lists of the title's\n\
         ; pipelines are kept, in place of the `pipelines` folder of the cache. A path with `;` or `#` in it\n\
         ; cannot be written here (the variable takes any).\n\
         ; Values: default, a folder's path. Takes effect at the next start. LARP_PIPELINE_CACHE_DIR wins over it.\n\
         pipeline_cache_dir = default\n\
         \n\
         ; Keep warmed graphics pipelines resident in system RAM. Enable only on PCs with 64 GB\n\
         ; or more of installed system RAM and sufficient commit headroom.\n\
         ; Values: default (off), off, on. Takes effect at the next start. LARP_KEEP_GRAPHICS_PIPELINES wins.\n\
         keep_graphics_pipelines = default\n",
    );
    out
}

// ----------------------------------------------------------- menu_style.ini

/// The menu's own file: `key = value`, rewritten sorted (`settings::menu::set_value`).
pub struct MenuFile {
    pub path: PathBuf,
    values: BTreeMap<String, String>,
}

impl MenuFile {
    pub fn load(path: PathBuf) -> io::Result<Self> {
        let values = read(&path)?
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let (k, v) = l.split_once('=')?;
                Some((k.trim().to_owned(), v.trim().to_owned()))
            })
            .filter(|(k, v)| !k.is_empty() && !v.is_empty())
            .collect();
        Ok(MenuFile { path, values })
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Sets `key` (removes it with `None` or an empty value) and saves.
    pub fn set(&mut self, key: &str, to: Option<&str>) -> io::Result<()> {
        match to.filter(|v| !v.is_empty()) {
            Some(v) => self.values.insert(key.to_owned(), v.to_owned()),
            None => self.values.remove(key),
        };
        let text: String = self
            .values
            .iter()
            .map(|(k, v)| format!("{k} = {v}\n"))
            .collect();
        write(&self.path, &text)
    }
}

// ------------------------------------------------------------- controls.ini

/// `controls.ini`, kept as its text (`mouse::upsert_ini_key`).
pub struct ControlsFile {
    pub path: PathBuf,
    text: String,
}

/// A `controls.ini` line's key (lower case) and value, comments left out.
fn controls_entry(line: &str) -> Option<(String, &str)> {
    let t = line.trim().trim_start_matches('\u{FEFF}');
    if t.starts_with([';', '#', '[']) {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    let v = v.split([';', '#']).next().unwrap_or("").trim();
    let k = k.trim();
    (!k.is_empty()).then(|| (k.to_ascii_lowercase(), v))
}

impl ControlsFile {
    pub fn load(path: PathBuf) -> io::Result<Self> {
        let text = read(&path)?.unwrap_or_default();
        Ok(ControlsFile { path, text })
    }

    fn eol(&self) -> &'static str {
        if self.text.contains('\n') && !self.text.contains("\r\n") {
            "\n"
        } else {
            "\r\n"
        }
    }

    /// Every key's value, its last non-empty line winning (`mouse::parse_ini_text`).
    pub fn entries(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for l in self.text.lines() {
            if let Some((k, v)) = controls_entry(l)
                && !v.is_empty()
            {
                out.insert(k, v.to_owned());
            }
        }
        out
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.entries().remove(&key.to_ascii_lowercase())
    }

    /// `key = value`: the first line of `key` or one of its `aliases` is
    /// replaced and any later one dropped; without one, a line is added.
    pub fn upsert(&mut self, key: &str, aliases: &[&str], value: &str) {
        let eol = self.eol();
        let is_key = |k: &str| {
            k.eq_ignore_ascii_case(key) || aliases.iter().any(|a| a.eq_ignore_ascii_case(k))
        };
        let mut replaced = false;
        let mut out: Vec<String> = Vec::new();
        for l in self.text.lines() {
            if controls_entry(l).is_some_and(|(k, _)| is_key(&k)) {
                if !replaced {
                    let bom = if l.starts_with('\u{FEFF}') {
                        "\u{FEFF}"
                    } else {
                        ""
                    };
                    out.push(format!("{bom}{key} = {value}"));
                    replaced = true;
                }
                continue;
            }
            out.push(l.to_owned());
        }
        if !replaced {
            if out.iter().all(|l| l.trim().is_empty()) {
                out.clear();
                out.push("# Mouse & Keyboard controls for larp (editable live via F10 -> Controls, or the LarpCity launcher)".to_owned());
            }
            out.push(format!("{key} = {value}"));
        }
        self.text = out.join(eol) + eol;
    }

    /// The text without the lines that set any of `keys` (comments and the rest stay).
    pub fn remove(&mut self, keys: &[&str]) {
        let eol = self.eol();
        let out: Vec<&str> = self
            .text
            .lines()
            .filter(|l| {
                !controls_entry(l)
                    .is_some_and(|(k, _)| keys.iter().any(|n| n.eq_ignore_ascii_case(&k)))
            })
            .collect();
        self.text = if out.is_empty() {
            String::new()
        } else {
            out.join(eol) + eol
        };
    }

    pub fn save(&self) -> io::Result<()> {
        write(&self.path, &self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(key: &str) -> &'static Setting {
        SETTINGS.iter().find(|s| s.key == key).unwrap()
    }

    #[test]
    fn default_file_lists_every_option_at_default() {
        let f = SettingsFile::parse(PathBuf::from("settings.ini"), &default_text(), false);
        for s in SETTINGS {
            assert_eq!(f.choice(s), Ok(None), "{}", s.key);
            assert_eq!(f.raw(s.key), Some("default"));
        }
    }

    #[test]
    fn set_keeps_comments_and_places_new_keys_in_their_section() {
        let text = "; top\n[picture]\nframe_rate = 30 ; mine\n\n[untested]\nwater_quality = low\n";
        let mut f = SettingsFile::parse(PathBuf::from("s.ini"), text, true);
        f.set_choice(setting("frame_rate"), Some(2));
        f.set_choice(setting("motion_blur"), Some(1));
        f.set_choice(setting("tree_quality"), None);
        let out = f.text();
        assert!(out.contains("frame_rate = 60 ; mine\n"), "{out}");
        assert!(
            out.contains("frame_rate = 60 ; mine\nmotion_blur = on\n"),
            "{out}"
        );
        assert!(
            out.contains("water_quality = low\ntree_quality = default\n"),
            "{out}"
        );
        assert!(out.starts_with("; top\n"));
    }

    #[test]
    fn choices_are_read_by_text_or_number() {
        let s = setting("upscaler_mode");
        assert_eq!(parse_choice(s, "Ultra Performance"), Some(5));
        assert_eq!(parse_choice(s, "ultra_performance"), Some(5));
        let fr = setting("frame_rate");
        assert_eq!(parse_choice(fr, "40"), Some(1));
        let f = SettingsFile::parse(PathBuf::from("s.ini"), "[picture]\nframe_rate = 57\n", true);
        assert_eq!(f.choice(fr), Err("57".to_owned()));
    }

    #[test]
    fn utf16_files_are_read() {
        let mut bytes = vec![0xFF, 0xFE];
        for u in "console = series-s\n".encode_utf16() {
            bytes.extend(u.to_le_bytes());
        }
        assert_eq!(decode(&bytes), "console = series-s\n");
    }

    #[test]
    fn controls_upsert_replaces_aliases_and_keeps_crlf() {
        let mut c = ControlsFile {
            path: PathBuf::new(),
            text: "; c\r\nmoveup = W\r\nsprint = SPACE\r\nmove_up = UP\r\n".into(),
        };
        c.upsert("move_up", &["moveup"], "W, UP");
        assert_eq!(c.text, "; c\r\nmove_up = W, UP\r\nsprint = SPACE\r\n");
        c.upsert("profile", &[], "custom");
        assert!(c.text.ends_with("profile = custom\r\n"));
        c.remove(&["sprint"]);
        assert!(!c.text.contains("sprint"));
        assert_eq!(c.get("MOVE_UP").as_deref(), Some("W, UP"));
    }
}
