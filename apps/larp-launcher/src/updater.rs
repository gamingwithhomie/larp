//! Self-contained GitHub Releases updater and folder-merging ZIP extractor
//! for `LarpLauncher`.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};

use crate::paths::{LarpPaths, decode_text};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
use crate::launcher::CREATE_NO_WINDOW;

/// GitHub repository owner for official LarpCity releases.
pub const GITHUB_OWNER: &str = "larpcity";
/// GitHub repository name for official LarpCity releases.
pub const GITHUB_REPO: &str = "larp";
/// GitHub Releases API endpoint.
pub const RELEASES_API_URL: &str = "https://api.github.com/repos/larpcity/larp/releases";
/// HTTP `User-Agent` header sent to GitHub API and asset downloads.
const USER_AGENT: &str = "LarpLauncher/0.1.0 (+https://github.com/larpcity/larp)";
/// Maximum HTTP redirects followed while downloading a release asset.
const MAX_REDIRECTS: usize = 5;

/// Strict allowlist of official GitHub release hosts.
const ALLOWED_HOSTS: &[&str] = &[
    "github.com",
    "api.github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "codeload.github.com",
];

/// Host platform/GPU target used to highlight the recommended `*-UPDATE.zip` asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformTarget {
    WindowsNvidia,
    WindowsAmd,
    LinuxProton,
    Unknown,
}

impl PlatformTarget {
    /// Expected asset filename suffix for this platform target, or `None` when
    /// the host GPU/platform could not be determined unambiguously.
    pub fn asset_hint(self) -> Option<&'static str> {
        match self {
            Self::WindowsNvidia => Some("windows-nvidia-update.zip"),
            Self::WindowsAmd => Some("windows-amd-update.zip"),
            Self::LinuxProton => Some("linux-proton-update.zip"),
            Self::Unknown => None,
        }
    }

    /// Human-readable label for the UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::WindowsNvidia => "Windows (NVIDIA)",
            Self::WindowsAmd => "Windows (AMD)",
            Self::LinuxProton => "Linux / Proton",
            Self::Unknown => "Unknown (select manually)",
        }
    }
}

/// A downloadable `*-UPDATE.zip` asset attached to a GitHub release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
}

/// Parsed metadata for a GitHub release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub name: String,
    pub published_at: String,
    pub prerelease: bool,
    pub body: String,
    pub html_url: String,
    pub assets: Vec<ReleaseAsset>,
}

/// High-level stage of an update operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateStage {
    Idle,
    FetchingReleases,
    Downloading,
    Extracting,
    Complete,
    Failed,
}

/// Live progress snapshot reported during download and extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateProgress {
    pub stage: UpdateStage,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub files_extracted: usize,
    pub total_files: usize,
    pub current_file: String,
}

/// Summary returned after a successful update installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallSummary {
    pub files_written: usize,
    pub files_skipped_protected: usize,
    pub self_updated: bool,
}

/// Marker file in the Larp root recording the installed GitHub release tag.
pub const RELEASE_MARKER_FILE: &str = "larp_release.txt";

/// Persists the installed GitHub release tag (e.g. `v0.9.0-rc1`) to
/// `larp_release.txt` in `root`.
pub fn save_installed_release_tag(root: &Path, tag: &str) -> Result<()> {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(root)
        .with_context(|| format!("failed to ensure root directory {}", root.display()))?;
    let marker = root.join(RELEASE_MARKER_FILE);
    fs::write(&marker, format!("{trimmed}\n"))
        .with_context(|| format!("failed to write {}", marker.display()))
}

/// Detects the currently installed LarpCity release version by checking:
/// 1. `larp_release.txt` in the Larp root (written on update install),
/// 2. `logs/play.log` header lines,
/// 3. `bin/larp.exe --version` as a final fallback.
pub fn detect_installed_version(paths: &LarpPaths) -> Option<String> {
    let marker = paths.root.join(RELEASE_MARKER_FILE);
    if let Ok(bytes) = fs::read(&marker) {
        let text = decode_text(&bytes);
        if let Some(first) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
            return Some(first.to_owned());
        }
    }

    let play_log = paths.logs_dir.join("play.log");
    if let Ok(bytes) = fs::read(&play_log) {
        let text = decode_text(&bytes);
        let head: String = text.lines().take(60).collect::<Vec<_>>().join("\n");
        if let Some(ver) = extract_version_from_text(&head) {
            return Some(ver);
        }
    }

    if paths.larp_exe.is_file() {
        let mut cmd = Command::new(&paths.larp_exe);
        cmd.arg("--version");
        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        if let Ok(output) = cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(ver) = extract_version_from_text(&stdout) {
                return Some(ver);
            }
            let trimmed = stdout.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.lines().next().unwrap_or(trimmed).trim().to_owned());
            }
        }
    }

    None
}

/// Extracts a version string (e.g. `v0.4.2`, `0.4.2-rc1`, `larp 0.1.0 (abc1234)`)
/// from command output or log header lines.
fn extract_version_from_text(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Look for explicit `larp <version>` or `version <version>` tokens.
        let lower = trimmed.to_ascii_lowercase();
        if let Some(idx) = lower.find("larp ") {
            let rest = trimmed[idx + 5..].trim();
            if rest.starts_with(|c: char| c.is_ascii_digit() || c == 'v' || c == 'V') {
                return Some(rest.to_owned());
            }
        }
        if let Some(idx) = lower.find("version ") {
            let rest = trimmed[idx + 8..].trim();
            if rest.starts_with(|c: char| c.is_ascii_digit() || c == 'v' || c == 'V') {
                return Some(rest.split_whitespace().next().unwrap_or(rest).to_owned());
            }
        }
        // Look for standalone semver-like `vX.Y` token.
        for tok in trimmed.split_whitespace() {
            let clean = tok.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | ',' | ';'));
            if let Some(rest) = clean.strip_prefix('v').or_else(|| clean.strip_prefix('V'))
                && rest.starts_with(|c: char| c.is_ascii_digit())
                && rest.contains('.')
            {
                return Some(clean.to_owned());
            }
        }
    }
    None
}

/// Parses GPU controller output from PowerShell `Get-CimInstance Win32_VideoController`
/// (`Name` and `AdapterCompatibility`) into a `PlatformTarget`.
///
/// Returns `None` when the output is empty, contains neither NVIDIA nor AMD
/// (e.g. Intel-only or Microsoft Basic Display Adapter), or contains both
/// NVIDIA and AMD (ambiguous hybrid system) so we never guess a wrong target.
pub fn parse_gpu_vendor_output(output: &str) -> Option<PlatformTarget> {
    let lower = output.to_ascii_lowercase();
    let has_nvidia = lower.contains("nvidia")
        || lower.contains("geforce")
        || lower.contains("quadro")
        || lower.contains("rtx");
    let has_amd = lower.contains("amd")
        || lower.contains("radeon")
        || lower.contains("advanced micro devices")
        || lower.contains("ati technologies");

    match (has_nvidia, has_amd) {
        (true, false) => Some(PlatformTarget::WindowsNvidia),
        (false, true) => Some(PlatformTarget::WindowsAmd),
        _ => None,
    }
}

/// Detects the recommended platform/GPU asset target for the current host.
///
/// On Windows, queries `Win32_VideoController` (`Name`, `AdapterCompatibility`)
/// via PowerShell `Get-CimInstance` without spawning a console window. Returns
/// [`PlatformTarget::Unknown`] if detection fails or is ambiguous rather than
/// guessing NVIDIA.
pub fn detect_platform_target() -> PlatformTarget {
    if cfg!(target_os = "linux") {
        return PlatformTarget::LinuxProton;
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance Win32_VideoController | Select-Object Name, AdapterCompatibility | Format-List",
        ]);
        cmd.stdin(Stdio::null());
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(output) = cmd.output()
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(target) = parse_gpu_vendor_output(&text) {
                return target;
            }
        }
    }

    PlatformTarget::Unknown
}

/// Returns the index of the recommended asset for `target`, if present.
/// Always returns `None` when `target` is [`PlatformTarget::Unknown`].
pub fn recommend_asset(assets: &[ReleaseAsset], target: PlatformTarget) -> Option<usize> {
    let hint = target.asset_hint()?;
    assets
        .iter()
        .position(|a| a.name.to_ascii_lowercase().ends_with(hint))
        .or_else(|| {
            let keyword = match target {
                PlatformTarget::WindowsNvidia => "nvidia",
                PlatformTarget::WindowsAmd => "amd",
                PlatformTarget::LinuxProton => "linux",
                PlatformTarget::Unknown => return None,
            };
            assets
                .iter()
                .position(|a| a.name.to_ascii_lowercase().contains(keyword))
        })
}

/// Validates that `url` uses HTTPS and points strictly to an official GitHub
/// release host.
pub fn validate_release_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    let Some(after_scheme) = trimmed.strip_prefix("https://") else {
        bail!("Release URL must use HTTPS: {trimmed}");
    };
    if after_scheme.is_empty() {
        bail!("Release URL is missing a host: {trimmed}");
    }

    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if authority.is_empty() {
        bail!("Release URL is missing an authority: {trimmed}");
    }
    if authority.contains('@') {
        bail!("Release URL must not contain userinfo (@): {trimmed}");
    }

    let host = match authority.rsplit_once(':') {
        Some((h, port)) => {
            if port != "443" {
                bail!("Release URL uses disallowed port '{port}': {trimmed}");
            }
            h
        }
        None => authority,
    };

    let host_lower = host.to_ascii_lowercase();
    if !ALLOWED_HOSTS.contains(&host_lower.as_str()) {
        bail!("Release URL host '{host}' is not on the official GitHub allowlist");
    }

    Ok(())
}

/// Minimal zero-dependency JSON value for parsing GitHub Releases API responses.
#[derive(Debug)]
enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(HashMap<String, JsonValue>),
}

impl JsonValue {
    fn as_object(&self) -> Option<&HashMap<String, JsonValue>> {
        match self {
            Self::Object(map) => Some(map),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(arr) => Some(arr),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Number(n) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonValue> {
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool(false)),
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            other => bail!("Unexpected token in JSON at byte {}: {other:?}", self.pos),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            bail!("Invalid JSON literal at byte {}", self.pos);
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len()
            && matches!(
                self.bytes[self.pos],
                b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-'
            )
        {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .context("invalid UTF-8 in JSON number")?;
        let n: f64 = s.parse().with_context(|| format!("invalid JSON number: {s}"))?;
        Ok(JsonValue::Number(n))
    }

    fn parse_hex4(&mut self) -> Result<u16> {
        if self.pos + 4 > self.bytes.len() {
            bail!("Truncated \\u escape in JSON string");
        }
        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .context("invalid UTF-8 in \\u escape")?;
        self.pos += 4;
        u16::from_str_radix(hex, 16).with_context(|| format!("invalid hex in \\u{hex}"))
    }

    fn parse_string(&mut self) -> Result<String> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            bail!("Expected '\"' at byte {}", self.pos);
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        bail!("Truncated escape in JSON string");
                    }
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                // UTF-16 surrogate pair
                                if self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u") {
                                    self.pos += 2;
                                    let low = self.parse_hex4()?;
                                    let cp = 0x10000
                                        + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    }
                                }
                            } else if let Some(ch) = char::from_u32(code as u32) {
                                out.push(ch);
                            }
                        }
                        other => bail!("Invalid JSON escape \\{}", other as char),
                    }
                }
                _ => {
                    // Decode UTF-8 scalar from slice
                    let start = self.pos - 1;
                    let s = std::str::from_utf8(&self.bytes[start..])
                        .or_else(|e| std::str::from_utf8(&self.bytes[start..start + e.valid_up_to()]))
                        .context("invalid UTF-8 in JSON string")?;
                    let ch = s.chars().next().ok_or_else(|| anyhow!("empty char"))?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        bail!("Unterminated JSON string");
    }

    fn parse_array(&mut self) -> Result<JsonValue> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                other => bail!("Expected ',' or ']' in JSON array, got {other:?}"),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue> {
        self.pos += 1; // '{'
        let mut map = HashMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            if self.peek() != Some(b':') {
                bail!("Expected ':' after JSON object key '{key}'");
            }
            self.pos += 1;
            let val = self.parse_value()?;
            map.insert(key, val);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                other => bail!("Expected ',' or '}}' in JSON object, got {other:?}"),
            }
        }
    }
}

/// Parses raw JSON from the GitHub Releases API into structured `ReleaseInfo`
/// entries, filtering assets to `*-UPDATE.zip` files with allowlisted URLs.
pub fn parse_releases_json(json: &str) -> Result<Vec<ReleaseInfo>> {
    let mut parser = JsonParser::new(json);
    let root = parser
        .parse_value()
        .context("failed to parse GitHub releases JSON")?;
    let items = root
        .as_array()
        .ok_or_else(|| anyhow!("GitHub releases JSON root is not an array"))?;

    let mut releases = Vec::with_capacity(items.len());
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        if obj.get("draft").and_then(JsonValue::as_bool).unwrap_or(false) {
            continue;
        }
        let Some(tag_name) = obj.get("tag_name").and_then(JsonValue::as_str) else {
            continue;
        };

        let mut assets = Vec::new();
        if let Some(raw_assets) = obj.get("assets").and_then(JsonValue::as_array) {
            for a in raw_assets {
                let Some(a_obj) = a.as_object() else {
                    continue;
                };
                let Some(a_name) = a_obj.get("name").and_then(JsonValue::as_str) else {
                    continue;
                };
                let Some(a_url) = a_obj
                    .get("browser_download_url")
                    .and_then(JsonValue::as_str)
                else {
                    continue;
                };
                if a_name.to_ascii_lowercase().ends_with("-update.zip")
                    && validate_release_url(a_url).is_ok()
                {
                    assets.push(ReleaseAsset {
                        name: a_name.to_owned(),
                        download_url: a_url.to_owned(),
                        size: a_obj.get("size").and_then(JsonValue::as_u64).unwrap_or(0),
                    });
                }
            }
        }

        let name = obj
            .get("name")
            .and_then(JsonValue::as_str)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(tag_name)
            .to_owned();

        releases.push(ReleaseInfo {
            tag_name: tag_name.to_owned(),
            name,
            published_at: obj
                .get("published_at")
                .and_then(JsonValue::as_str)
                .unwrap_or_default()
                .to_owned(),
            prerelease: obj
                .get("prerelease")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false),
            body: obj
                .get("body")
                .and_then(JsonValue::as_str)
                .unwrap_or_default()
                .to_owned(),
            html_url: obj
                .get("html_url")
                .and_then(JsonValue::as_str)
                .unwrap_or_default()
                .to_owned(),
            assets,
        });
    }

    Ok(releases)
}

fn curl_binary() -> &'static str {
    if cfg!(windows) { "curl.exe" } else { "curl" }
}

struct HttpResponseHead {
    status: u16,
    location: Option<String>,
    content_length: Option<u64>,
}

fn parse_http_head(raw_headers: &[u8]) -> Result<HttpResponseHead> {
    let text = String::from_utf8_lossy(raw_headers);
    let mut lines = text.lines();
    let status_line = lines
        .next()
        .ok_or_else(|| anyhow!("Empty HTTP response headers"))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| anyhow!("Malformed HTTP status line: {status_line:?}"))?;

    let mut location = None;
    let mut content_length = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("location") {
                location = Some(val.to_owned());
            } else if key.eq_ignore_ascii_case("content-length") {
                content_length = val.parse::<u64>().ok();
            }
        }
    }

    Ok(HttpResponseHead {
        status,
        location,
        content_length,
    })
}

/// Performs a single HTTPS GET via system `curl` without following redirects,
/// streaming the response body into a `Vec<u8>` with optional progress updates.
fn curl_get_once(
    url: &str,
    extra_headers: &[&str],
    progress_name: Option<&str>,
    fallback_total: Option<u64>,
    on_progress: &mut impl FnMut(UpdateProgress),
) -> Result<(HttpResponseHead, Vec<u8>)> {
    validate_release_url(url)?;

    let mut cmd = Command::new(curl_binary());
    cmd.args([
        "-sS",
        "-i",
        "--proto",
        "=https",
        "--max-redirs",
        "0",
        "--connect-timeout",
        "15",
        "--max-time",
        "180",
        "-A",
        USER_AGENT,
    ]);
    for h in extra_headers {
        cmd.args(["-H", h]);
    }
    cmd.arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to spawn {} for HTTPS request", curl_binary()))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("curl stdout pipe unavailable"))?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    let mut head: Option<HttpResponseHead> = None;
    let mut body = Vec::new();

    loop {
        let n = stdout.read(&mut buf).context("failed reading curl stdout")?;
        if n == 0 {
            break;
        }
        if head.is_none() {
            raw.extend_from_slice(&buf[..n]);
            if let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                let parsed = parse_http_head(&raw[..split])?;
                let initial_body = &raw[split + 4..];
                body.extend_from_slice(initial_body);
                if let Some(name) = progress_name
                    && (200..300).contains(&parsed.status)
                {
                    on_progress(UpdateProgress {
                        stage: UpdateStage::Downloading,
                        downloaded_bytes: body.len() as u64,
                        total_bytes: parsed.content_length.or(fallback_total),
                        files_extracted: 0,
                        total_files: 0,
                        current_file: name.to_owned(),
                    });
                }
                head = Some(parsed);
                raw.clear();
            }
        } else {
            body.extend_from_slice(&buf[..n]);
            if let Some(name) = progress_name
                && let Some(ref h) = head
                && (200..300).contains(&h.status)
            {
                on_progress(UpdateProgress {
                    stage: UpdateStage::Downloading,
                    downloaded_bytes: body.len() as u64,
                    total_bytes: h.content_length.or(fallback_total),
                    files_extracted: 0,
                    total_files: 0,
                    current_file: name.to_owned(),
                });
            }
        }
    }

    let output = child.wait_with_output().context("failed waiting for curl")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("HTTPS request failed: {}", stderr.trim());
    }

    let head = head.ok_or_else(|| anyhow!("Incomplete HTTP response (missing header terminator)"))?;
    Ok((head, body))
}

/// Fetches the list of official LarpCity releases from GitHub.
pub fn fetch_releases() -> Result<Vec<ReleaseInfo>> {
    let mut noop = |_| {};
    let (head, body) = curl_get_once(
        RELEASES_API_URL,
        &["Accept: application/vnd.github+json"],
        None,
        None,
        &mut noop,
    )?;

    if !(200..300).contains(&head.status) {
        bail!("GitHub Releases API returned HTTP {}", head.status);
    }

    let text = String::from_utf8(body).context("GitHub Releases API response is not valid UTF-8")?;
    parse_releases_json(&text)
}

/// Downloads a release asset while validating every redirect hop against the
/// strict GitHub URL allowlist.
pub fn download_asset(
    asset: &ReleaseAsset,
    mut on_progress: impl FnMut(UpdateProgress),
) -> Result<Vec<u8>> {
    validate_release_url(&asset.download_url)?;
    let mut current_url = asset.download_url.clone();
    let fallback_total = (asset.size > 0).then_some(asset.size);

    for hop in 0..=MAX_REDIRECTS {
        let (head, body) = curl_get_once(
            &current_url,
            &[],
            Some(&asset.name),
            fallback_total,
            &mut on_progress,
        )?;
        if matches!(head.status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                bail!("Too many redirects while downloading {}", asset.name);
            }
            let location = head
                .location
                .ok_or_else(|| anyhow!("Redirect HTTP {} missing Location header", head.status))?;
            validate_release_url(&location)?;
            current_url = location;
            continue;
        }
        if !(200..300).contains(&head.status) {
            bail!("Download of {} failed with HTTP {}", asset.name, head.status);
        }
        return Ok(body);
    }

    bail!("Too many redirects while downloading {}", asset.name);
}

/// Parses `tasklist /FI "IMAGENAME eq larp.exe" /NH` (table or CSV) output and
/// returns `true` if a running `larp.exe` process is listed.
pub fn parse_tasklist_has_larp(output: &str) -> bool {
    output.lines().any(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return false;
        }
        let first_csv = trimmed
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"');
        if first_csv.eq_ignore_ascii_case("larp.exe") {
            return true;
        }
        trimmed
            .split_whitespace()
            .next()
            .is_some_and(|tok| tok.eq_ignore_ascii_case("larp.exe"))
    })
}

/// Returns `true` if `root/bin/larp.exe` exists and cannot be opened
/// exclusively for writing (e.g. it is currently running or held open).
pub fn is_larp_exe_locked(root: &Path) -> bool {
    let larp_exe = root.join("bin").join("larp.exe");
    if !larp_exe.is_file() {
        return false;
    }

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&larp_exe)
            .is_err()
    }

    #[cfg(not(windows))]
    {
        fs::OpenOptions::new()
            .write(true)
            .open(&larp_exe)
            .is_err()
    }
}

/// Checks whether `larp.exe` is currently running externally (via `tasklist`
/// on Windows) or whether `root/bin/larp.exe` is locked against exclusive writes.
pub fn is_larp_running_or_locked(root: &Path) -> bool {
    if is_larp_exe_locked(root) {
        return true;
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", "IMAGENAME eq larp.exe", "/NH"]);
        cmd.stdin(Stdio::null());
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(output) = cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if parse_tasklist_has_larp(&stdout) {
                return true;
            }
        }
    }

    false
}

/// Refuses update installation if the launcher knows the game is running or if
/// an external `larp.exe` process is running / holds a lock on `bin/larp.exe`.
pub fn ensure_larp_not_running(root: &Path, game_running: bool) -> Result<()> {
    if game_running || is_larp_running_or_locked(root) {
        bail!(
            "Cannot install update while LarpCity (larp.exe) is running or locked. Close the game first."
        );
    }
    Ok(())
}

/// Downloads and installs a release asset into `paths.root`.
pub fn install_update(
    paths: &LarpPaths,
    asset: &ReleaseAsset,
    game_running: bool,
    mut on_progress: impl FnMut(UpdateProgress),
) -> Result<InstallSummary> {
    ensure_larp_not_running(&paths.root, game_running)?;
    let zip_bytes = download_asset(asset, &mut on_progress)?;
    extract_update_zip(&zip_bytes, &paths.root, game_running, on_progress)
}

/// Downloads and installs a release asset into `paths.root` and persists
/// `release_tag` to `larp_release.txt` on success.
pub fn install_release(
    paths: &LarpPaths,
    release_tag: &str,
    asset: &ReleaseAsset,
    game_running: bool,
    on_progress: impl FnMut(UpdateProgress),
) -> Result<InstallSummary> {
    let summary = install_update(paths, asset, game_running, on_progress)?;
    save_installed_release_tag(&paths.root, release_tag)?;
    Ok(summary)
}

/// Validates a raw ZIP entry path against Zip-Slip, absolute paths, drive
/// prefixes, UNC paths, NUL bytes, and NTFS alternate data streams.
pub fn validate_zip_entry_path(raw: &str) -> Result<PathBuf> {
    if raw.is_empty() {
        bail!("ZIP entry has an empty path");
    }
    if raw.contains('\0') {
        bail!("ZIP entry path contains NUL byte: {raw:?}");
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        bail!("ZIP entry path must be relative (leading slash/UNC): {raw:?}");
    }
    if raw.contains(':') {
        bail!("ZIP entry path contains drive prefix or NTFS alternate data stream: {raw:?}");
    }

    let mut out = PathBuf::new();
    for segment in raw.split(['/', '\\']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            bail!("ZIP entry path contains parent traversal '..': {raw:?}");
        }
        out.push(segment);
    }

    if out.as_os_str().is_empty() {
        bail!("ZIP entry path resolves to empty path: {raw:?}");
    }

    Ok(out)
}

/// Returns `true` if `rel` (relative to the Larp root) is a protected user file
/// or directory that must never be overwritten or deleted during an update.
pub fn is_protected_user_path(rel: &Path) -> bool {
    let mut comps = rel.components();
    let Some(first) = comps.next() else {
        return false;
    };
    let first_str = first.as_os_str().to_string_lossy();
    let has_more = comps.next().is_some();

    if first_str.eq_ignore_ascii_case("data") || first_str.eq_ignore_ascii_case("cache") {
        return true;
    }

    if !has_more {
        return first_str.eq_ignore_ascii_case("options.ini")
            || first_str.eq_ignore_ascii_case("controls.ini")
            || first_str.eq_ignore_ascii_case("game_dir.txt")
            || first_str.eq_ignore_ascii_case("game-dir.txt")
            || first_str.eq_ignore_ascii_case("launcher_prefs.ini");
    }

    false
}

/// Parsed central-directory entry from a ZIP archive.
struct ZipEntry {
    path: PathBuf,
    is_dir: bool,
    compression_method: u16,
    compressed_size: usize,
    uncompressed_size: usize,
    local_header_offset: usize,
}

/// Parses the ZIP Central Directory and validates every entry for path safety
/// and symlink rejection.
fn parse_zip_entries(zip: &[u8]) -> Result<Vec<ZipEntry>> {
    const EOCD_SIG: [u8; 4] = [0x50, 0x4B, 0x05, 0x06];
    const CD_SIG: [u8; 4] = [0x50, 0x4B, 0x01, 0x02];
    const UNIX_SYMLINK_MODE: u32 = 0o120_000;
    const UNIX_FILE_TYPE_MASK: u32 = 0o170_000;

    if zip.len() < 22 {
        bail!("Archive is too small to be a valid ZIP file");
    }

    let search_start = zip.len().saturating_sub(22 + 65_535);
    let eocd_pos = (search_start..=zip.len() - 22)
        .rev()
        .find(|&i| zip[i..i + 4] == EOCD_SIG)
        .ok_or_else(|| anyhow!("ZIP End of Central Directory record not found"))?;

    let total_entries = u16::from_le_bytes([zip[eocd_pos + 10], zip[eocd_pos + 11]]) as usize;
    let cd_size = u32::from_le_bytes([
        zip[eocd_pos + 12],
        zip[eocd_pos + 13],
        zip[eocd_pos + 14],
        zip[eocd_pos + 15],
    ]) as usize;
    let cd_offset = u32::from_le_bytes([
        zip[eocd_pos + 16],
        zip[eocd_pos + 17],
        zip[eocd_pos + 18],
        zip[eocd_pos + 19],
    ]) as usize;

    if cd_offset.saturating_add(cd_size) > zip.len() {
        bail!("ZIP Central Directory extends past end of archive");
    }

    let mut entries = Vec::with_capacity(total_entries);
    let mut pos = cd_offset;
    for _ in 0..total_entries {
        if pos + 46 > zip.len() || zip[pos..pos + 4] != CD_SIG {
            bail!("Invalid ZIP Central Directory header at offset {pos}");
        }

        let version_made_by = u16::from_le_bytes([zip[pos + 4], zip[pos + 5]]);
        let compression_method = u16::from_le_bytes([zip[pos + 10], zip[pos + 11]]);
        let compressed_size = u32::from_le_bytes([
            zip[pos + 20],
            zip[pos + 21],
            zip[pos + 22],
            zip[pos + 23],
        ]) as usize;
        let uncompressed_size = u32::from_le_bytes([
            zip[pos + 24],
            zip[pos + 25],
            zip[pos + 26],
            zip[pos + 27],
        ]) as usize;
        let name_len = u16::from_le_bytes([zip[pos + 28], zip[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([zip[pos + 30], zip[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([zip[pos + 32], zip[pos + 33]]) as usize;
        let external_attr = u32::from_le_bytes([
            zip[pos + 38],
            zip[pos + 39],
            zip[pos + 40],
            zip[pos + 41],
        ]);
        let local_header_offset = u32::from_le_bytes([
            zip[pos + 42],
            zip[pos + 43],
            zip[pos + 44],
            zip[pos + 45],
        ]) as usize;

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end + extra_len + comment_len > zip.len() {
            bail!("ZIP Central Directory entry truncated at offset {pos}");
        }

        let raw_name = std::str::from_utf8(&zip[name_start..name_end])
            .context("ZIP entry filename is not valid UTF-8")?;

        // Reject Unix symlinks encoded in external file attributes.
        let host_os = version_made_by >> 8;
        let unix_mode = external_attr >> 16;
        if (host_os == 3 || unix_mode != 0) && (unix_mode & UNIX_FILE_TYPE_MASK) == UNIX_SYMLINK_MODE
        {
            bail!("ZIP entry is a symlink and is rejected for safety: {raw_name:?}");
        }

        let is_dir = raw_name.ends_with('/') || raw_name.ends_with('\\');
        let path = validate_zip_entry_path(raw_name)?;

        entries.push(ZipEntry {
            path,
            is_dir,
            compression_method,
            compressed_size,
            uncompressed_size,
            local_header_offset,
        });

        pos = name_end + extra_len + comment_len;
    }

    Ok(entries)
}

/// Detects whether every entry in `entries` lives under a single top-level
/// wrapper directory (e.g. `Larp/`), returning that wrapper component if so.
fn detect_single_top_level_wrapper(entries: &[ZipEntry]) -> Option<String> {
    let mut wrapper: Option<String> = None;
    for entry in entries {
        let mut comps = entry.path.components();
        let first = comps.next()?.as_os_str().to_str()?.to_owned();
        let has_more = comps.next().is_some();
        if !has_more && !entry.is_dir {
            // A file sits directly at the archive root, so there is no wrapper folder.
            return None;
        }
        match &wrapper {
            None => wrapper = Some(first),
            Some(existing) if existing.eq_ignore_ascii_case(&first) => {}
            Some(_) => return None,
        }
    }
    wrapper
}

/// Decompresses a single ZIP entry's payload (Stored or raw Deflate via `zlib-rs`).
fn read_zip_entry_data(zip: &[u8], entry: &ZipEntry) -> Result<Vec<u8>> {
    const LFH_SIG: [u8; 4] = [0x50, 0x4B, 0x03, 0x04];
    let off = entry.local_header_offset;
    if off + 30 > zip.len() || zip[off..off + 4] != LFH_SIG {
        bail!(
            "Invalid ZIP local file header for {}",
            entry.path.display()
        );
    }
    let name_len = u16::from_le_bytes([zip[off + 26], zip[off + 27]]) as usize;
    let extra_len = u16::from_le_bytes([zip[off + 28], zip[off + 29]]) as usize;
    let data_start = off + 30 + name_len + extra_len;
    let data_end = data_start.saturating_add(entry.compressed_size);
    if data_end > zip.len() {
        bail!(
            "ZIP entry data extends past end of archive for {}",
            entry.path.display()
        );
    }
    let compressed = &zip[data_start..data_end];

    match entry.compression_method {
        0 => Ok(compressed.to_vec()),
        8 => {
            let mut out = vec![0u8; entry.uncompressed_size];
            let (decompressed, rc) = zlib_rs::decompress_slice(
                &mut out,
                compressed,
                zlib_rs::InflateConfig { window_bits: -15 },
            );
            if rc != zlib_rs::ReturnCode::Ok {
                bail!(
                    "Failed to deflate-decompress {} (zlib-rs error: {rc:?})",
                    entry.path.display()
                );
            }
            let len = decompressed.len();
            out.truncate(len);
            Ok(out)
        }
        other => bail!(
            "Unsupported ZIP compression method {other} for {}",
            entry.path.display()
        ),
    }
}

static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

/// RAII guard for a temporary update staging directory; removes it on drop
/// whether extraction succeeds or fails.
struct StagingDirGuard {
    path: PathBuf,
}

impl StagingDirGuard {
    fn create_in(parent: &Path) -> Result<Self> {
        let pid = std::process::id();
        let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = parent.join(format!(".larp_update_staging_{pid}_{nanos}_{seq}"));
        fs::create_dir_all(&path).with_context(|| {
            format!(
                "failed to create update staging directory {}",
                path.display()
            )
        })?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn is_launcher_exe_path(rel_path: &Path) -> bool {
    rel_path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("LarpLauncher.exe"))
}

/// Extracts a LarpCity update ZIP archive into `root`, merging folders,
/// overwriting runtime files, stripping a single top-level wrapper folder,
/// preserving protected user files, and safely renaming `LarpLauncher.exe`
/// to `LarpLauncher.exe.old` on Windows if replaced.
///
/// Extraction is staged into a temporary directory first and validated
/// completely before `root` is modified or `LarpLauncher.exe` is renamed.
pub fn extract_update_zip(
    zip_bytes: &[u8],
    root: &Path,
    game_running: bool,
    on_progress: impl FnMut(UpdateProgress),
) -> Result<InstallSummary> {
    extract_update_zip_with_staging_parent(
        zip_bytes,
        root,
        &std::env::temp_dir(),
        game_running,
        on_progress,
    )
}

fn extract_update_zip_with_staging_parent(
    zip_bytes: &[u8],
    root: &Path,
    staging_parent: &Path,
    game_running: bool,
    mut on_progress: impl FnMut(UpdateProgress),
) -> Result<InstallSummary> {
    ensure_larp_not_running(root, game_running)?;

    let entries = parse_zip_entries(zip_bytes)?;
    let wrapper = detect_single_top_level_wrapper(&entries);
    let total_files = entries.iter().filter(|e| !e.is_dir).count();

    // Phase 1: Stage and validate every entry inside a temporary directory
    // before touching `root` or renaming `LarpLauncher.exe`.
    let staging = StagingDirGuard::create_in(staging_parent)?;
    let mut staged_dirs: Vec<PathBuf> = Vec::new();
    let mut staged_files: Vec<PathBuf> = Vec::new();
    let mut files_skipped_protected = 0usize;

    for entry in &entries {
        let rel_path = if let Some(ref prefix) = wrapper {
            match entry.path.strip_prefix(prefix) {
                Ok(stripped) if !stripped.as_os_str().is_empty() => stripped.to_path_buf(),
                _ => continue,
            }
        } else {
            entry.path.clone()
        };

        if is_protected_user_path(&rel_path) {
            if !entry.is_dir {
                files_skipped_protected += 1;
            }
            continue;
        }

        let staged_dest = staging.path().join(&rel_path);
        if entry.is_dir {
            fs::create_dir_all(&staged_dest).with_context(|| {
                format!("failed to create staging directory {}", staged_dest.display())
            })?;
            staged_dirs.push(rel_path);
            continue;
        }

        if let Some(parent) = staged_dest.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("failed to create staging directory {}", parent.display())
            })?;
        }

        let data = read_zip_entry_data(zip_bytes, entry)?;
        fs::write(&staged_dest, &data).with_context(|| {
            format!("failed to write staged file {}", staged_dest.display())
        })?;
        staged_files.push(rel_path);
    }

    // Phase 2: Re-check that larp.exe was not launched while staging before
    // modifying `root` or renaming `LarpLauncher.exe`.
    ensure_larp_not_running(root, game_running)?;

    // Phase 3: Commit staged files into `root`, copying `LarpLauncher.exe` last
    // so `.old` renaming happens only after all other files are safely in place.
    fs::create_dir_all(root)
        .with_context(|| format!("failed to ensure root directory {}", root.display()))?;

    for rel_dir in &staged_dirs {
        let dest = root.join(rel_dir);
        fs::create_dir_all(&dest)
            .with_context(|| format!("failed to create directory {}", dest.display()))?;
    }

    let (launcher_files, regular_files): (Vec<&PathBuf>, Vec<&PathBuf>) = staged_files
        .iter()
        .partition(|p| is_launcher_exe_path(p));

    let mut files_written = 0usize;
    let mut self_updated = false;
    let mut processed_files = files_skipped_protected;

    for rel_path in regular_files.into_iter().chain(launcher_files) {
        let src = staging.path().join(rel_path);
        let dest = root.join(rel_path);

        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create directory {}", parent.display()))?;
        }

        if is_launcher_exe_path(rel_path) && dest.exists() {
            let old_path = dest.with_extension("exe.old");
            let _ = fs::remove_file(&old_path);
            fs::rename(&dest, &old_path).with_context(|| {
                format!(
                    "failed to rename running launcher {} to {}",
                    dest.display(),
                    old_path.display()
                )
            })?;
            self_updated = true;
        }

        fs::copy(&src, &dest)
            .with_context(|| format!("failed to write updated file {}", dest.display()))?;
        // Ensure file is flushed and handle closed.
        let _ = File::open(&dest);

        files_written += 1;
        processed_files += 1;
        on_progress(UpdateProgress {
            stage: UpdateStage::Extracting,
            downloaded_bytes: 0,
            total_bytes: None,
            files_extracted: processed_files,
            total_files,
            current_file: rel_path.to_string_lossy().into_owned(),
        });
    }

    drop(staging);

    on_progress(UpdateProgress {
        stage: UpdateStage::Complete,
        downloaded_bytes: 0,
        total_bytes: None,
        files_extracted: processed_files,
        total_files,
        current_file: String::new(),
    });

    Ok(InstallSummary {
        files_written,
        files_skipped_protected,
        self_updated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("larp-launcher-updater-{tag}-{nanos}-{seq}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Minimal ZIP builder for unit tests (supports Stored entries and custom Unix external_attr).
    struct TestZipBuilder {
        buf: Vec<u8>,
        central_dir: Vec<u8>,
        count: u16,
    }

    impl TestZipBuilder {
        fn new() -> Self {
            Self {
                buf: Vec::new(),
                central_dir: Vec::new(),
                count: 0,
            }
        }

        fn add_entry_with_method(
            &mut self,
            name: &str,
            compressed: &[u8],
            uncompressed_size: u32,
            method: u16,
            version_made_by: u16,
            external_attr: u32,
        ) {
            let local_offset = self.buf.len() as u32;
            let name_bytes = name.as_bytes();
            let comp_size = compressed.len() as u32;

            // Local file header
            self.buf.extend_from_slice(&[0x50, 0x4B, 0x03, 0x04]);
            self.buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // flags
            self.buf.extend_from_slice(&method.to_le_bytes()); // method
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // mod time
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // mod date
            self.buf.extend_from_slice(&0u32.to_le_bytes()); // crc32
            self.buf.extend_from_slice(&comp_size.to_le_bytes()); // compressed size
            self.buf.extend_from_slice(&uncompressed_size.to_le_bytes()); // uncompressed size
            self.buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
            self.buf.extend_from_slice(name_bytes);
            self.buf.extend_from_slice(compressed);

            // Central directory header
            self.central_dir.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
            self.central_dir.extend_from_slice(&version_made_by.to_le_bytes());
            self.central_dir.extend_from_slice(&20u16.to_le_bytes());
            self.central_dir.extend_from_slice(&0u16.to_le_bytes());
            self.central_dir.extend_from_slice(&method.to_le_bytes());
            self.central_dir.extend_from_slice(&0u16.to_le_bytes());
            self.central_dir.extend_from_slice(&0u16.to_le_bytes());
            self.central_dir.extend_from_slice(&0u32.to_le_bytes());
            self.central_dir.extend_from_slice(&comp_size.to_le_bytes());
            self.central_dir.extend_from_slice(&uncompressed_size.to_le_bytes());
            self.central_dir.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            self.central_dir.extend_from_slice(&0u16.to_le_bytes());
            self.central_dir.extend_from_slice(&0u16.to_le_bytes());
            self.central_dir.extend_from_slice(&0u16.to_le_bytes());
            self.central_dir.extend_from_slice(&0u16.to_le_bytes());
            self.central_dir.extend_from_slice(&external_attr.to_le_bytes());
            self.central_dir.extend_from_slice(&local_offset.to_le_bytes());
            self.central_dir.extend_from_slice(name_bytes);

            self.count += 1;
        }

        fn add_entry(&mut self, name: &str, data: &[u8], version_made_by: u16, external_attr: u32) {
            self.add_entry_with_method(name, data, data.len() as u32, 0, version_made_by, external_attr);
        }

        fn add_file(&mut self, name: &str, data: &[u8]) {
            self.add_entry(name, data, 0x031E, 0o100_644 << 16);
        }

        fn add_corrupt_deflate_file(&mut self, name: &str) {
            self.add_entry_with_method(
                name,
                &[0xFF, 0xFF, 0xFF, 0xFF],
                64,
                8,
                0x031E,
                0o100_644 << 16,
            );
        }

        fn add_dir(&mut self, name: &str) {
            self.add_entry(name, b"", 0x031E, 0o040_755 << 16);
        }

        fn add_symlink(&mut self, name: &str, target: &str) {
            self.add_entry(name, target.as_bytes(), 0x031E, 0o120_777 << 16);
        }

        fn finish(mut self) -> Vec<u8> {
            let cd_offset = self.buf.len() as u32;
            let cd_size = self.central_dir.len() as u32;
            self.buf.extend_from_slice(&self.central_dir);

            // End of Central Directory
            self.buf.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06]);
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf.extend_from_slice(&self.count.to_le_bytes());
            self.buf.extend_from_slice(&self.count.to_le_bytes());
            self.buf.extend_from_slice(&cd_size.to_le_bytes());
            self.buf.extend_from_slice(&cd_offset.to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf
        }
    }

    #[test]
    fn url_allowlist_accepts_official_github_https_and_rejects_others() {
        // Valid official GitHub HTTPS URLs
        assert!(validate_release_url("https://api.github.com/repos/larpcity/larp/releases").is_ok());
        assert!(validate_release_url("https://github.com/larpcity/larp/releases/download/v1.0/windows-nvidia-UPDATE.zip").is_ok());
        assert!(validate_release_url("https://objects.githubusercontent.com/github-production-release-asset-2e65be/123").is_ok());
        assert!(validate_release_url("https://release-assets.githubusercontent.com/asset/456").is_ok());
        assert!(validate_release_url("https://codeload.github.com/larpcity/larp/zip/main").is_ok());
        assert!(validate_release_url("https://github.com:443/larpcity/larp").is_ok());

        // Invalid: non-HTTPS, untrusted hosts, spoofed subdomains, userinfo, non-443 port
        assert!(validate_release_url("http://github.com/larpcity/larp/releases").is_err());
        assert!(validate_release_url("https://evil.com/windows-nvidia-UPDATE.zip").is_err());
        assert!(validate_release_url("https://github.com.evil.com/release.zip").is_err());
        assert!(validate_release_url("https://notgithub.com/release.zip").is_err());
        assert!(validate_release_url("https://github.com@evil.com/release.zip").is_err());
        assert!(validate_release_url("https://github.com:8443/larpcity/larp").is_err());
        assert!(validate_release_url("file:///C:/Windows/System32/cmd.exe").is_err());
    }

    #[test]
    fn zip_slip_and_unsafe_paths_are_rejected() {
        assert!(validate_zip_entry_path("../evil.exe").is_err());
        assert!(validate_zip_entry_path("bin/../../evil.exe").is_err());
        assert!(validate_zip_entry_path("/etc/passwd").is_err());
        assert!(validate_zip_entry_path("\\Windows\\System32\\evil.dll").is_err());
        assert!(validate_zip_entry_path("C:\\Windows\\evil.exe").is_err());
        assert!(validate_zip_entry_path("\\\\server\\share\\evil.exe").is_err());
        assert!(validate_zip_entry_path("bin/larp.exe:hidden_stream").is_err());
        assert!(validate_zip_entry_path("bin/larp\0.exe").is_err());

        // Symlink entry inside a ZIP must be rejected
        let mut z = TestZipBuilder::new();
        z.add_symlink("bin/link", "../secret");
        let bytes = z.finish();
        let root = temp_dir("symlink");
        let err = extract_update_zip(&bytes, &root, false, |_| {}).unwrap_err();
        assert!(err.to_string().contains("symlink"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_merging_and_single_wrapper_stripping_and_self_update() {
        let root = temp_dir("merge");
        fs::create_dir_all(root.join("bin").join("dlss")).unwrap();
        fs::write(root.join("bin").join("larp.exe"), b"old-binary").unwrap();
        fs::write(root.join("bin").join("keep-extra.txt"), b"keep-me").unwrap();
        fs::write(root.join("LarpLauncher.exe"), b"old-launcher").unwrap();

        let mut z = TestZipBuilder::new();
        z.add_dir("Larp/");
        z.add_dir("Larp/bin/");
        z.add_file("Larp/bin/larp.exe", b"new-binary");
        z.add_file("Larp/bin/shader-replace/new.dxil", b"dxil-data");
        z.add_file("Larp/LarpLauncher.exe", b"new-launcher");
        let zip_bytes = z.finish();

        // Guard: refuses when game is running
        assert!(extract_update_zip(&zip_bytes, &root, true, |_| {}).is_err());

        let summary = extract_update_zip(&zip_bytes, &root, false, |_| {}).unwrap();
        assert_eq!(summary.files_written, 3);
        assert_eq!(summary.files_skipped_protected, 0);
        assert!(summary.self_updated);

        // Updated runtime files
        assert_eq!(fs::read(root.join("bin").join("larp.exe")).unwrap(), b"new-binary");
        assert_eq!(
            fs::read(root.join("bin").join("shader-replace").join("new.dxil")).unwrap(),
            b"dxil-data"
        );
        // Existing sibling file preserved (folder merged, not wiped)
        assert_eq!(fs::read(root.join("bin").join("keep-extra.txt")).unwrap(), b"keep-me");
        // Launcher safely renamed to .old and replaced
        assert_eq!(fs::read(root.join("LarpLauncher.exe.old")).unwrap(), b"old-launcher");
        assert_eq!(fs::read(root.join("LarpLauncher.exe")).unwrap(), b"new-launcher");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn protected_user_files_are_never_overwritten() {
        let root = temp_dir("protected");
        fs::create_dir_all(root.join("data").join("7952987A")).unwrap();
        fs::create_dir_all(root.join("cache")).unwrap();
        fs::write(root.join("data").join("7952987A").join("settings.ini"), b"user-settings").unwrap();
        fs::write(root.join("cache").join("shaders.bin"), b"user-cache").unwrap();
        fs::write(root.join("options.ini"), b"user-options").unwrap();
        fs::write(root.join("controls.ini"), b"user-controls").unwrap();
        fs::write(root.join("game_dir.txt"), b"C:\\MyGame").unwrap();
        fs::write(root.join("game-dir.txt"), b"C:\\MyGame").unwrap();
        fs::write(root.join("launcher_prefs.ini"), b"profile=series-s\n").unwrap();

        let mut z = TestZipBuilder::new();
        z.add_file("bin/larp.exe", b"new-larp");
        z.add_file("data/7952987A/settings.ini", b"overwrite-attempt");
        z.add_file("cache/shaders.bin", b"overwrite-attempt");
        z.add_file("options.ini", b"overwrite-attempt");
        z.add_file("controls.ini", b"overwrite-attempt");
        z.add_file("game_dir.txt", b"overwrite-attempt");
        z.add_file("game-dir.txt", b"overwrite-attempt");
        z.add_file("launcher_prefs.ini", b"profile=series-x\n");
        let zip_bytes = z.finish();

        let summary = extract_update_zip(&zip_bytes, &root, false, |_| {}).unwrap();
        assert_eq!(summary.files_written, 1);
        assert_eq!(summary.files_skipped_protected, 7);

        assert_eq!(fs::read(root.join("bin").join("larp.exe")).unwrap(), b"new-larp");
        assert_eq!(
            fs::read(root.join("data").join("7952987A").join("settings.ini")).unwrap(),
            b"user-settings"
        );
        assert_eq!(fs::read(root.join("cache").join("shaders.bin")).unwrap(), b"user-cache");
        assert_eq!(fs::read(root.join("options.ini")).unwrap(), b"user-options");
        assert_eq!(fs::read(root.join("controls.ini")).unwrap(), b"user-controls");
        assert_eq!(fs::read(root.join("game_dir.txt")).unwrap(), b"C:\\MyGame");
        assert_eq!(fs::read(root.join("game-dir.txt")).unwrap(), b"C:\\MyGame");
        assert_eq!(
            fs::read(root.join("launcher_prefs.ini")).unwrap(),
            b"profile=series-s\n"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_releases_json_and_recommend_assets() {
        let sample = r#"[
            {
                "tag_name": "v0.9.0-rc1",
                "name": "LarpCity v0.9.0 RC1",
                "published_at": "2026-12-01T10:00:00Z",
                "prerelease": true,
                "draft": false,
                "body": "- Faster shader compile\n- AMD fixes",
                "html_url": "https://github.com/larpcity/larp/releases/tag/v0.9.0-rc1",
                "assets": [
                    {
                        "name": "larp-windows-nvidia-UPDATE.zip",
                        "browser_download_url": "https://github.com/larpcity/larp/releases/download/v0.9.0-rc1/larp-windows-nvidia-UPDATE.zip",
                        "size": 12345678
                    },
                    {
                        "name": "larp-windows-amd-UPDATE.zip",
                        "browser_download_url": "https://github.com/larpcity/larp/releases/download/v0.9.0-rc1/larp-windows-amd-UPDATE.zip",
                        "size": 12345000
                    },
                    {
                        "name": "larp-linux-proton-UPDATE.zip",
                        "browser_download_url": "https://github.com/larpcity/larp/releases/download/v0.9.0-rc1/larp-linux-proton-UPDATE.zip",
                        "size": 11000000
                    },
                    {
                        "name": "SHA256SUMS.txt",
                        "browser_download_url": "https://github.com/larpcity/larp/releases/download/v0.9.0-rc1/SHA256SUMS.txt",
                        "size": 256
                    },
                    {
                        "name": "spoofed-UPDATE.zip",
                        "browser_download_url": "https://evil.example.com/spoofed-UPDATE.zip",
                        "size": 999
                    }
                ]
            }
        ]"#;

        let releases = parse_releases_json(sample).unwrap();
        assert_eq!(releases.len(), 1);
        let rel = &releases[0];
        assert_eq!(rel.tag_name, "v0.9.0-rc1");
        assert_eq!(rel.published_at, "2026-12-01T10:00:00Z");
        assert!(rel.prerelease);
        assert!(rel.body.contains("Faster shader compile"));
        assert_eq!(rel.assets.len(), 3);

        assert_eq!(recommend_asset(&rel.assets, PlatformTarget::WindowsNvidia), Some(0));
        assert_eq!(recommend_asset(&rel.assets, PlatformTarget::WindowsAmd), Some(1));
        assert_eq!(recommend_asset(&rel.assets, PlatformTarget::LinuxProton), Some(2));
    }

    #[test]
    fn release_marker_file_takes_precedence_over_log_fallback() {
        let root = temp_dir("release-marker");
        let paths = LarpPaths::from_root(root.clone());

        // Initially nothing detected
        assert_eq!(detect_installed_version(&paths), None);

        // Fallback to logs/play.log when larp_release.txt is absent
        fs::create_dir_all(&paths.logs_dir).unwrap();
        fs::write(
            paths.logs_dir.join("play.log"),
            "LarpCity starting up (larp v0.8.0-beta)\n",
        )
        .unwrap();
        assert_eq!(
            detect_installed_version(&paths).as_deref(),
            Some("v0.8.0-beta)")
        );

        // Writing larp_release.txt takes precedence over logs/play.log
        save_installed_release_tag(&paths.root, "v0.9.1-rc2").unwrap();
        assert_eq!(
            detect_installed_version(&paths).as_deref(),
            Some("v0.9.1-rc2")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn gpu_vendor_parsing_and_unknown_target_returns_no_recommendation() {
        // Clear NVIDIA-only output (PowerShell Format-List style)
        let nvidia_out = "Name                 : NVIDIA GeForce RTX 4090\r\nAdapterCompatibility : NVIDIA\r\n";
        assert_eq!(
            parse_gpu_vendor_output(nvidia_out),
            Some(PlatformTarget::WindowsNvidia)
        );

        // Clear AMD-only output
        let amd_out = "Name                 : AMD Radeon RX 7900 XTX\r\nAdapterCompatibility : Advanced Micro Devices, Inc.\r\n";
        assert_eq!(
            parse_gpu_vendor_output(amd_out),
            Some(PlatformTarget::WindowsAmd)
        );

        // Hybrid Intel iGPU + discrete NVIDIA dGPU -> unambiguously NVIDIA
        let intel_plus_nvidia = "\
Name                 : Intel(R) UHD Graphics 770
AdapterCompatibility : Intel Corporation

Name                 : NVIDIA GeForce RTX 4070
AdapterCompatibility : NVIDIA
";
        assert_eq!(
            parse_gpu_vendor_output(intel_plus_nvidia),
            Some(PlatformTarget::WindowsNvidia)
        );

        // Ambiguous hybrid (both AMD iGPU + NVIDIA dGPU) -> None (never guess)
        let ambiguous = "\
Name                 : AMD Radeon(TM) Graphics
AdapterCompatibility : Advanced Micro Devices, Inc.

Name                 : NVIDIA GeForce RTX 4060 Laptop GPU
AdapterCompatibility : NVIDIA
";
        assert_eq!(parse_gpu_vendor_output(ambiguous), None);

        // Intel-only / empty / unrecognized -> None (never guess NVIDIA)
        assert_eq!(
            parse_gpu_vendor_output("Name : Intel(R) Arc(TM) A770\nAdapterCompatibility : Intel Corporation"),
            None
        );
        assert_eq!(
            parse_gpu_vendor_output("Name : Microsoft Basic Display Adapter\nAdapterCompatibility : (Standard display types)"),
            None
        );
        assert_eq!(parse_gpu_vendor_output(""), None);

        // Unknown target must never pre-select an asset
        let assets = vec![
            ReleaseAsset {
                name: "larp-windows-nvidia-UPDATE.zip".to_owned(),
                download_url: "https://github.com/larpcity/larp/releases/download/v1/larp-windows-nvidia-UPDATE.zip".to_owned(),
                size: 100,
            },
            ReleaseAsset {
                name: "larp-windows-amd-UPDATE.zip".to_owned(),
                download_url: "https://github.com/larpcity/larp/releases/download/v1/larp-windows-amd-UPDATE.zip".to_owned(),
                size: 100,
            },
        ];
        assert_eq!(PlatformTarget::Unknown.asset_hint(), None);
        assert_eq!(recommend_asset(&assets, PlatformTarget::Unknown), None);
    }

    #[test]
    fn external_larp_running_or_locked_refuses_install_and_leaves_root_untouched() {
        // Pure tasklist output parsing (table and CSV)
        assert!(parse_tasklist_has_larp(
            "larp.exe                     12345 Console                    1     50,000 K\r\n"
        ));
        assert!(parse_tasklist_has_larp(
            "\"larp.exe\",\"12345\",\"Console\",\"1\",\"50,000 K\"\r\n"
        ));
        assert!(!parse_tasklist_has_larp(
            "INFO: No tasks are running which match the specified criteria.\r\n"
        ));
        assert!(!parse_tasklist_has_larp(
            "LarpLauncher.exe             4321 Console                    1     25,000 K\r\n"
        ));
        assert!(!parse_tasklist_has_larp(""));

        // Exclusive write-lock check on root/bin/larp.exe
        let root = temp_dir("larp-locked");
        fs::create_dir_all(root.join("bin")).unwrap();
        let larp_exe = root.join("bin").join("larp.exe");
        let launcher_exe = root.join("LarpLauncher.exe");
        fs::write(&larp_exe, b"old-larp").unwrap();
        fs::write(&launcher_exe, b"old-launcher").unwrap();

        let mut z = TestZipBuilder::new();
        z.add_file("LarpLauncher.exe", b"new-launcher");
        z.add_file("bin/larp.exe", b"new-larp");
        z.add_file("bin/new_file.dll", b"new-dll");
        let zip_bytes = z.finish();

        #[cfg(windows)]
        {
            // Holding an open handle prevents exclusive write-lock (share_mode(0))
            let _lock_handle = File::open(&larp_exe).unwrap();
            assert!(is_larp_exe_locked(&root));

            let err = extract_update_zip(&zip_bytes, &root, false, |_| {}).unwrap_err();
            assert!(
                err.to_string().contains("running") || err.to_string().contains("locked"),
                "unexpected error message: {err}"
            );

            // Root must remain completely untouched (no .old rename, no new files)
            assert_eq!(fs::read(&larp_exe).unwrap(), b"old-larp");
            assert_eq!(fs::read(&launcher_exe).unwrap(), b"old-launcher");
            assert!(!root.join("LarpLauncher.exe.old").exists());
            assert!(!root.join("bin").join("new_file.dll").exists());

            drop(_lock_handle);
            assert!(!is_larp_exe_locked(&root));
        }

        // Also verify explicit game_running=true refusal leaves root untouched
        let err = extract_update_zip(&zip_bytes, &root, true, |_| {}).unwrap_err();
        assert!(err.to_string().contains("running"));
        assert_eq!(fs::read(&larp_exe).unwrap(), b"old-larp");
        assert_eq!(fs::read(&launcher_exe).unwrap(), b"old-launcher");
        assert!(!root.join("LarpLauncher.exe.old").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn staged_zip_extraction_cleans_up_staging_and_aborts_cleanly_on_error() {
        let staging_parent = temp_dir("staging-parent");

        // 1. Valid ZIP succeeds and cleans up staging directory completely
        let root_ok = temp_dir("staging-ok");
        fs::write(root_ok.join("LarpLauncher.exe"), b"old-launcher").unwrap();
        let mut z_ok = TestZipBuilder::new();
        z_ok.add_file("LarpLauncher.exe", b"new-launcher");
        z_ok.add_file("bin/larp.exe", b"new-larp");
        let zip_ok = z_ok.finish();

        let summary = extract_update_zip_with_staging_parent(
            &zip_ok,
            &root_ok,
            &staging_parent,
            false,
            |_| {},
        )
        .unwrap();
        assert_eq!(summary.files_written, 2);
        assert!(summary.self_updated);
        assert_eq!(fs::read(root_ok.join("LarpLauncher.exe")).unwrap(), b"new-launcher");
        assert_eq!(fs::read(root_ok.join("LarpLauncher.exe.old")).unwrap(), b"old-launcher");
        assert_eq!(fs::read(root_ok.join("bin").join("larp.exe")).unwrap(), b"new-larp");
        assert_eq!(
            fs::read_dir(&staging_parent).unwrap().count(),
            0,
            "staging directory must be cleaned up on success"
        );

        // 2. Valid files followed by a Zip-Slip entry fail and leave root untouched
        let root_slip = temp_dir("staging-slip");
        fs::write(root_slip.join("LarpLauncher.exe"), b"old-launcher").unwrap();
        let mut z_slip = TestZipBuilder::new();
        z_slip.add_file("LarpLauncher.exe", b"new-launcher");
        z_slip.add_file("bin/good.dll", b"good-dll");
        z_slip.add_file("../evil.exe", b"evil");
        let zip_slip = z_slip.finish();

        assert!(
            extract_update_zip_with_staging_parent(
                &zip_slip,
                &root_slip,
                &staging_parent,
                false,
                |_| {},
            )
            .is_err()
        );
        assert_eq!(fs::read(root_slip.join("LarpLauncher.exe")).unwrap(), b"old-launcher");
        assert!(!root_slip.join("LarpLauncher.exe.old").exists());
        assert!(!root_slip.join("bin").join("good.dll").exists());
        assert_eq!(
            fs::read_dir(&staging_parent).unwrap().count(),
            0,
            "staging directory must be cleaned up on Zip-Slip error"
        );

        // 3. Valid files followed by a corrupt deflate entry fail DURING staging and leave root untouched
        let root_corrupt = temp_dir("staging-corrupt");
        fs::write(root_corrupt.join("LarpLauncher.exe"), b"old-launcher").unwrap();
        let mut z_corrupt = TestZipBuilder::new();
        z_corrupt.add_file("LarpLauncher.exe", b"new-launcher");
        z_corrupt.add_file("bin/good.dll", b"good-dll");
        z_corrupt.add_corrupt_deflate_file("bin/corrupt.dll");
        let zip_corrupt = z_corrupt.finish();

        assert!(
            extract_update_zip_with_staging_parent(
                &zip_corrupt,
                &root_corrupt,
                &staging_parent,
                false,
                |_| {},
            )
            .is_err()
        );
        assert_eq!(fs::read(root_corrupt.join("LarpLauncher.exe")).unwrap(), b"old-launcher");
        assert!(!root_corrupt.join("LarpLauncher.exe.old").exists());
        assert!(!root_corrupt.join("bin").join("good.dll").exists());
        assert!(!root_corrupt.join("bin").join("corrupt.dll").exists());
        assert_eq!(
            fs::read_dir(&staging_parent).unwrap().count(),
            0,
            "staging directory must be cleaned up on corrupt entry error"
        );

        let _ = fs::remove_dir_all(&root_ok);
        let _ = fs::remove_dir_all(&root_slip);
        let _ = fs::remove_dir_all(&root_corrupt);
        let _ = fs::remove_dir_all(&staging_parent);
    }
}
