//! Achievements, as the title awards them, shown by larp: a notice with the achievement's icon
//! and a chime when one is unlocked, and a page of all of them on F5.
//!
//! The list (names, descriptions, grades, icons) is not part of larp: users build it from their
//! own copy of the title's trophy set with `tools/achievements-pack/make-pack.ps1`, into
//! `achievements\` beside `bin\` (`achievements.tsv` and `icons\tropNNNN.rgba`, 128 x 128
//! straight RGBA; optionally `sound.wav`, played in place of the built-in chime). Without that
//! folder nothing here runs and no hook is placed.
//!
//! The title awards an achievement through its award routine (build 1.0.2.1: RVA 0x3db9950,
//! `(status, local gamer, achievement id, percent)`), which then asks Xbox Live to record it;
//! larp has no Xbox Live, so that request goes nowhere. We watch the routine's entry instead:
//! the id is the trophy's number (the platinum, 0, is ours to give when every other is
//! unlocked), the percent says how far a progressive one is (100: unlocked).
//!
//! What has been unlocked is kept in `achievements\progress.txt`, a file of larp's own. The
//! title's save files are never opened, read or written here: a save loaded with achievements
//! already earned is credited when the title awards them again on load (it re-awards what its
//! progress has reached), which shows as one notice for the lot.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use larp_loader::callhook::{self, Regs};

use crate::settings::look::{BODY_FACE, Canvas, Font, HEAD_FACE, Rgb, TITLE_FACE};

/// The BLAKE3 of the one executable the award routine's offset and arguments were read from
/// (Series X build 1.0.2.1). Any other image gets no hook, whatever bytes sit at the offset.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The title's award routine (build 1.0.2.1) and its first instructions (push r14, rsi, rdi,
/// rbp, rbx), checked as well before the hook is placed.
const AWARD_ENTRY: usize = 0x03db_9950;
const AWARD_PROLOGUE: [u8; 6] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53];

// ---- Design tokens: every colour the notice and the page use, by role. ----
/// The page's ground (hsl 228 22% 9%).
const BACKGROUND: Rgb = (18, 20, 28);
/// A tile, a card (hsl 228 20% 14%).
const SURFACE: Rgb = (29, 32, 43);
/// An unlocked tile, lifted (hsl 228 20% 19%).
const SURFACE_RAISED: Rgb = (39, 43, 58);
/// Lines and empty bars (hsl 228 16% 28%).
const BORDER: Rgb = (60, 66, 84);
const TEXT: Rgb = (244, 245, 250);
const TEXT_MUTED: Rgb = (150, 156, 176);
/// The accent, a Vice City sunset: pink into orange.
const PRIMARY: Rgb = (255, 92, 141);
const PRIMARY_END: Rgb = (255, 168, 76);
/// The header's band, the accent at night.
const HEADER_FROM: Rgb = (52, 22, 54);
const HEADER_TO: Rgb = (64, 34, 30);
const SUCCESS: Rgb = (92, 214, 146);
const PLATINUM: Rgb = (176, 204, 236);
const GOLD: Rgb = (242, 192, 72);
const SILVER: Rgb = (192, 198, 208);
const BRONZE: Rgb = (205, 132, 76);

/// How solid the page is over the game.
const PAGE_OPACITY: f32 = 0.96;

struct Achievement {
    id: u32,
    grade: char,
    hidden: bool,
    progressive: bool,
    name: String,
    detail: String,
    icon: Vec<u8>,
}

struct Pack {
    list: Vec<Achievement>,
    /// The icons' side in pixels.
    side: u32,
    game_icon: Vec<u8>,
    dir: PathBuf,
}

#[derive(Clone, Copy, Default)]
struct Got {
    percent: u32,
    /// When it was unlocked (Unix seconds), 0 while it is not.
    when: u64,
}

static PACK: OnceLock<Option<Pack>> = OnceLock::new();
static PROGRESS: Mutex<Option<HashMap<u32, Got>>> = Mutex::new(None);
static BOARD_OPEN: AtomicBool = AtomicBool::new(false);
static EVENTS: Mutex<Option<Sender<(i32, u32)>>> = Mutex::new(None);

/// Whether the user has built an achievements list (see the module). Looked at once: without
/// one, nothing is hooked and F5 keeps its old use (force on-foot mode, `mouse.rs`).
pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| pack_dir().is_some())
}

/// The list's folder: `achievements` beside larp's `bin` (or inside it).
fn pack_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bin = exe.parent()?;
    [bin.parent().map(|p| p.join("achievements")), Some(bin.join("achievements"))]
        .into_iter()
        .flatten()
        .find(|d| d.join("icons").is_dir())
}

fn load_pack() -> Option<Pack> {
    let dir = pack_dir()?;
    let tsv = std::fs::read_to_string(dir.join("achievements.tsv")).ok()?;
    let side = 128u32;
    let icon = |name: &str| std::fs::read(dir.join("icons").join(name)).ok().filter(|b| b.len() == (side * side * 4) as usize);
    let mut list = Vec::new();
    for line in tsv.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 7 {
            continue;
        }
        let Ok(id) = f[0].trim().parse::<u32>() else { continue };
        list.push(Achievement {
            id,
            grade: grade_of(f[1]),
            hidden: f[2] == "1",
            progressive: f[4] == "1",
            name: f[5].to_owned(),
            detail: f[6].to_owned(),
            icon: icon(&format!("trop{id:04}.rgba")).unwrap_or_default(),
        });
    }
    list.sort_by_key(|a| a.id);
    tracing::info!(count = list.len(), dir = %dir.display(), "achievements: list loaded");
    let game_icon = icon("game.rgba").unwrap_or_default();
    (!list.is_empty()).then(|| Pack { list, side, game_icon, dir })
}

/// A grade column's letter (`P`, `G`, `S` or `B`), whatever its case or length (`silver` is `S`).
fn grade_of(field: &str) -> char {
    field.trim().chars().next().map_or('B', |c| c.to_ascii_uppercase())
}

fn pack() -> Option<&'static Pack> {
    PACK.get_or_init(load_pack).as_ref()
}

fn progress_path(p: &Pack) -> PathBuf {
    p.dir.join("progress.txt")
}

fn load_progress(p: &Pack) -> HashMap<u32, Got> {
    let mut got = HashMap::new();
    if let Ok(text) = std::fs::read_to_string(progress_path(p)) {
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = line.split('\t').collect();
            if let (Some(Ok(id)), Some(Ok(percent))) = (f.first().map(|v| v.parse()), f.get(1).map(|v| v.parse())) {
                let when = f.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);
                got.insert(id, Got { percent, when });
            }
        }
    }
    got
}

/// Writes larp's own progress file (a new file put in place of the old one).
fn save_progress(p: &Pack, got: &HashMap<u32, Got>) {
    let mut ids: Vec<_> = got.keys().copied().collect();
    ids.sort_unstable();
    let mut text = String::from("# larp achievements: id, percent, unlocked at (Unix seconds). Not a game save.\n");
    for id in ids {
        let g = got[&id];
        text.push_str(&format!("{id}\t{}\t{}\n", g.percent, g.when));
    }
    let path = progress_path(p);
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &path)).is_err() {
        tracing::warn!(path = %path.display(), "achievements: the progress file could not be written");
    }
}

fn progress() -> HashMap<u32, Got> {
    let mut g = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(pack().map(load_progress).unwrap_or_default());
    }
    g.clone().unwrap_or_default()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Places the hook on the award routine and starts the worker that keeps the progress and
/// shows the notices.
///
/// Only the executable whose BLAKE3 is [`BUILD_1_0_2_1`] is hooked: on any other, nothing is
/// read from the image, no hook is placed and no worker starts.
///
/// # Safety
/// `base` is the mapped title image whose original BLAKE3 is `blake3_hex`; no title thread
/// runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !supported(blake3_hex) {
        tracing::info!("achievements: not build 1.0.2.1; the award routine is not hooked");
        return;
    }
    if !enabled() {
        tracing::debug!("achievements: no achievements folder beside bin; off");
        return;
    }
    // SAFETY: the caller's promise.
    if let Err(e) = unsafe { callhook::hook_entry(base + AWARD_ENTRY, &AWARD_PROLOGUE, award_entered) } {
        tracing::warn!(error = %e, "achievements: award routine not found (another build?); achievements are not tracked");
        return;
    }
    let (send, receive) = channel();
    *EVENTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(send);
    let _ = std::thread::Builder::new().name("larp-achievements".into()).spawn(move || worker(receive));
    tracing::info!("achievements: watching the game's award routine");
}

/// Whether `blake3_hex` is the build the award routine was read from (the whole hash).
fn supported(blake3_hex: &str) -> bool {
    blake3_hex.trim().eq_ignore_ascii_case(BUILD_1_0_2_1)
}

/// At the award routine's entry: `r8d` the achievement, `r9d` the percent.
///
/// # Safety
/// Called only by the `callhook` thunk, with `regs` its saved registers on its stack.
unsafe extern "C" fn award_entered(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers.
    let r = unsafe { &*regs };
    let (id, percent) = (r.r8 as u32 as i32, r.r9 as u32);
    if let Some(s) = EVENTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = s.send((id, percent));
    }
}

/// What one award changed: newly unlocked ids.
fn apply(p: &Pack, got: &mut HashMap<u32, Got>, id: i32, percent: u32) -> Vec<u32> {
    let mut unlocked = Vec::new();
    let Some(a) = u32::try_from(id).ok().and_then(|id| p.list.iter().find(|a| a.id == id)) else {
        tracing::warn!(id, percent, "achievements: the game awarded an id not in the list");
        return unlocked;
    };
    let percent = percent.min(100);
    let entry = got.entry(a.id).or_default();
    if percent > entry.percent {
        if percent >= 100 && entry.percent < 100 {
            entry.when = now();
            unlocked.push(a.id);
        }
        entry.percent = percent;
    }
    // The platinum: every other one unlocked.
    let platinum = p.list.iter().find(|a| a.grade == 'P');
    if let Some(pl) = platinum
        && got.get(&pl.id).is_none_or(|g| g.percent < 100)
        && p.list.iter().filter(|a| a.grade != 'P').all(|a| got.get(&a.id).is_some_and(|g| g.percent >= 100))
    {
        got.insert(pl.id, Got { percent: 100, when: now() });
        unlocked.push(pl.id);
    }
    unlocked
}

fn worker(events: Receiver<(i32, u32)>) {
    let Some(p) = pack() else {
        tracing::warn!("achievements: no list found (achievements\\achievements.tsv beside bin)");
        // Keep logging what the game awards, to check the ids.
        while let Ok((id, percent)) = events.recv() {
            tracing::info!(id, percent, "achievements: the game awarded");
        }
        return;
    };
    let mut got = progress();
    while let Ok(first) = events.recv() {
        // An award, and any that follow it closely (a loaded save's at once).
        let mut batch = vec![first];
        while let Ok(more) = events.recv_timeout(Duration::from_millis(600)) {
            batch.push(more);
        }
        let mut unlocked = Vec::new();
        let mut changed = false;
        for (id, percent) in batch {
            tracing::info!(id, percent, "achievements: the game awarded");
            let before = got.get(&(id as u32)).map(|g| g.percent);
            unlocked.extend(apply(p, &mut got, id, percent));
            changed |= got.get(&(id as u32)).map(|g| g.percent) != before;
        }
        if !changed && unlocked.is_empty() {
            continue;
        }
        save_progress(p, &got);
        *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = Some(got.clone());
        if BOARD_OPEN.load(Ordering::Acquire) {
            show_board();
        }
        match unlocked.len() {
            0 => {}
            1..=3 => {
                for id in unlocked {
                    if let Some(a) = p.list.iter().find(|a| a.id == id) {
                        tracing::info!(id, name = %a.name, "achievements: unlocked");
                        toast(Card::One(id));
                    }
                }
            }
            n => {
                tracing::info!(count = n, "achievements: credited at once (a loaded save)");
                toast(Card::Many(n));
            }
        }
    }
}

// ---- The chime ----

/// A short two-note bell, made here (16-bit mono WAV).
fn chime() -> &'static [u8] {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(|| {
        let rate = 44_100u32;
        let n = (rate as f32 * 1.2) as usize;
        let notes = [(0.0f32, 1318.51f32, 0.55f32), (0.12, 1975.53, 0.50)];
        let mut samples = vec![0f32; n];
        for (start, freq, amp) in notes {
            let s0 = (start * rate as f32) as usize;
            for (i, v) in samples.iter_mut().enumerate().skip(s0) {
                let t = (i - s0) as f32 / rate as f32;
                let attack = (t / 0.004).min(1.0);
                let env = attack * (-t / 0.32).exp();
                let w = std::f32::consts::TAU * freq * t;
                *v += amp * env * (w.sin() + 0.25 * (2.0 * w).sin() + 0.08 * (3.0 * w).sin());
            }
        }
        let peak = samples.iter().fold(0f32, |m, v| m.max(v.abs())).max(1e-3);
        let gain = 0.30 / peak;
        let data: Vec<u8> = samples.iter().flat_map(|v| (((v * gain).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        let mut wav = Vec::with_capacity(44 + data.len());
        wav.extend(b"RIFF");
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        wav
    })
}

// SAFETY (declaration): `PlaySoundW`'s signature as in Windows' `mmsystem.h`.
#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u16, module: isize, flags: u32) -> i32;
}

/// Whether `bytes` look like a WAV file small enough to keep in memory.
fn is_wav(bytes: &[u8]) -> bool {
    bytes.len() > 44 && bytes.len() <= 32 << 20 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
}

/// The notice's sound: the user's own `achievements\sound.wav` if there is one, else the chime.
fn sound() -> &'static [u8] {
    static SOUND: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    SOUND
        .get_or_init(|| {
            let path = pack()?.dir.join("sound.wav");
            let bytes = std::fs::read(&path).ok()?;
            if is_wav(&bytes) {
                tracing::info!(path = %path.display(), "achievements: the user's sound is used");
                Some(bytes)
            } else {
                tracing::warn!(path = %path.display(), "achievements: sound.wav is not a WAV file; the chime is used");
                None
            }
        })
        .as_deref()
        .unwrap_or_else(chime)
}

fn play_chime() {
    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    // SAFETY: a WAV in memory that lives as long as the process.
    unsafe { PlaySoundW(sound().as_ptr().cast(), 0, SND_ASYNC | SND_NODEFAULT | SND_MEMORY) };
}

// ---- Drawing ----

fn font(face: &'static str, px: f32, weight: i32) -> Font {
    (face, px.round().max(6.0) as u32, weight)
}

fn grade_colour(g: char) -> Rgb {
    match g {
        'P' => PLATINUM,
        'G' => GOLD,
        'S' => SILVER,
        _ => BRONZE,
    }
}

fn grade_name(g: char) -> &'static str {
    match g {
        'P' => "Platinum",
        'G' => "Gold",
        'S' => "Silver",
        _ => "Bronze",
    }
}

/// A Unix time as "9 Dec 2026" (UTC).
fn date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

#[derive(Clone, Copy)]
enum Card {
    One(u32),
    Many(usize),
}

/// The notice's card for an output `h` high (opaque RGBA, its size).
fn paint_card(card: Card, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    let p = pack()?;
    let k = (h as f32 / 1080.0).max(0.5);
    let (cw, ch) = ((470.0 * k).round() as u32, (108.0 * k).round() as u32);
    let mut c = Canvas::new(cw, ch, false)?;
    let (w, hh) = (cw as f32, ch as f32);
    c.rect(0.0, 0.0, w, hh, SURFACE, 1.0, true);
    c.gradient(0.0, 0.0, 6.0 * k, hh, PRIMARY, PRIMARY);
    c.gradient(6.0 * k, hh - 3.0 * k, w, hh, PRIMARY, PRIMARY_END);
    c.outline(0.0, 0.0, w, hh, k.max(1.0), BORDER, 1.0);
    let s = 76.0 * k;
    let (ix, iy) = (20.0 * k, (hh - 3.0 * k - s) / 2.0);
    let tx = ix + s + 16.0 * k;
    let room = w - tx - 16.0 * k;
    let (label, name, detail, grade, icon) = match card {
        Card::One(id) => {
            let a = p.list.iter().find(|a| a.id == id)?;
            ("ACHIEVEMENT UNLOCKED", a.name.clone(), a.detail.clone(), Some(a.grade), &a.icon)
        }
        Card::Many(n) => (
            "ACHIEVEMENTS CREDITED",
            format!("{n} achievements from your save"),
            "Press F5 to see them all".to_owned(),
            None,
            &p.game_icon,
        ),
    };
    c.rect(ix, iy, ix + s, iy + s, BACKGROUND, 1.0, true);
    c.image(ix, iy, s, icon, p.side, 0.0, 1.0);
    c.text(tx, 26.0 * k, label, font(HEAD_FACE, 15.0 * k, 600), PRIMARY);
    let nf = font(TITLE_FACE, 25.0 * k, 600);
    let name = c.fitted(&name, nf, room);
    c.text(tx, 54.0 * k, &name, nf, TEXT);
    let mut dx = tx;
    if let Some(g) = grade {
        c.disc(tx + 5.0 * k, 81.0 * k, 5.0 * k, grade_colour(g));
        dx += 15.0 * k;
    }
    let df = font(BODY_FACE, 13.0 * k, 400);
    let detail = c.fitted(&detail, df, w - dx - 16.0 * k);
    c.text(dx, 81.0 * k, &detail, df, TEXT_MUTED);
    Some((cw, ch, c.finish()))
}

/// The card `card` at `slide` pixels in from the right of a wider transparent picture, at `fade`.
fn compose(card: &(u32, u32, Vec<[u8; 4]>), room: u32, slide: f32, fade: f32) -> (u32, u32, Vec<[u8; 4]>) {
    let (cw, ch, px) = card;
    let w = cw + room;
    let mut out = vec![[0u8; 4]; (w * ch) as usize];
    let dx = slide.round().clamp(0.0, room as f32) as u32;
    for y in 0..*ch {
        for x in 0..*cw {
            let [r, g, b, a] = px[(y * cw + x) as usize];
            out[(y * w + x + dx) as usize] = [r, g, b, (f32::from(a) * fade).round() as u8];
        }
    }
    (w, *ch, out)
}

/// Shows one notice: slides and fades in, holds, fades out (blocks the worker meanwhile).
fn toast(card: Card) {
    play_chime();
    let started = Instant::now();
    let (fade_in, hold, fade_out) = (0.32f32, 5.0f32, 0.40f32);
    let total = fade_in + hold + fade_out;
    let ease = |t: f32| 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
    loop {
        let t = started.elapsed().as_secs_f32();
        if t >= total {
            break;
        }
        let (slide, fade) = if t < fade_in {
            let e = ease(t / fade_in);
            (1.0 - e, e)
        } else if t < fade_in + hold {
            (0.0, 1.0)
        } else {
            (0.0, 1.0 - ease((t - fade_in - hold) / fade_out))
        };
        larp_gpu::overlay::show_toast(Arc::new(move |_w, h| {
            let k = (h as f32 / 1080.0).max(0.5);
            let room = (56.0 * k).round() as u32;
            let card = paint_card(card, h)?;
            Some(compose(&card, room, slide * room as f32, fade))
        }));
        // Frames while moving; one show for the hold.
        if t >= fade_in && t < fade_in + hold {
            std::thread::sleep(Duration::from_secs_f32(fade_in + hold - t));
        } else {
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    larp_gpu::overlay::hide_toast();
}

/// F5: shows the page of achievements, or hides it.
pub fn toggle_board() {
    if !enabled() {
        return;
    }
    if BOARD_OPEN.fetch_xor(true, Ordering::AcqRel) {
        tracing::info!("achievements: page hidden (F5)");
        larp_gpu::overlay::hide_board();
    } else {
        tracing::info!("achievements: page shown (F5)");
        show_board();
    }
}

fn show_board() {
    larp_gpu::overlay::show_board(Arc::new(paint_board));
}

fn paint_board(w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    let p = pack()?;
    let got = progress();
    let k = (h as f32 / 1080.0).max(0.5);
    let bw = ((1760.0 * k).round() as u32).min(w.saturating_sub(16));
    let bh = ((1000.0 * k).round() as u32).min(h.saturating_sub(16));
    if bw < 480 || bh < 320 {
        return None;
    }
    let mut c = Canvas::new(bw, bh, false)?;
    let (pw, ph) = (bw as f32, bh as f32);
    let unlocked = |id: u32| got.get(&id).is_some_and(|g| g.percent >= 100);
    let total = p.list.len();
    let done = p.list.iter().filter(|a| unlocked(a.id)).count();

    // Ground and header.
    c.rect(0.0, 0.0, pw, ph, BACKGROUND, 1.0, true);
    let head = 116.0 * k;
    c.gradient(0.0, 0.0, pw, head, HEADER_FROM, HEADER_TO);
    c.gradient(0.0, head - 3.0 * k, pw, head, PRIMARY, PRIMARY_END);
    let pad = 32.0 * k;
    c.text(pad, 48.0 * k, "ACHIEVEMENTS", font(TITLE_FACE, 42.0 * k, 600), TEXT);
    c.text(pad + 2.0 * k, 88.0 * k, "Unlocked as you play", font(BODY_FACE, 15.0 * k, 400), TEXT_MUTED);
    c.text_right(pw - pad, 48.0 * k, &format!("{done} / {total}"), font(TITLE_FACE, 42.0 * k, 600), TEXT);
    let percent = if total > 0 { done * 100 / total } else { 0 };
    c.text_right(pw - pad, 88.0 * k, &format!("{percent}% complete"), font(BODY_FACE, 15.0 * k, 400), TEXT_MUTED);

    // Grades, and the bar of all of them.
    let gx0 = pw * 0.36;
    let slot = 150.0 * k;
    for (i, g) in ['P', 'G', 'S', 'B'].into_iter().enumerate() {
        let all = p.list.iter().filter(|a| a.grade == g).count();
        let have = p.list.iter().filter(|a| a.grade == g && unlocked(a.id)).count();
        let x = gx0 + i as f32 * slot;
        c.disc(x + 7.0 * k, 44.0 * k, 7.0 * k, grade_colour(g));
        c.text(x + 22.0 * k, 44.0 * k, &format!("{} {have}/{all}", grade_name(g)), font(BODY_FACE, 15.0 * k, 400), TEXT);
    }
    let (bx, by, bwid, bht) = (gx0, 80.0 * k, slot * 4.0 - 24.0 * k, 10.0 * k);
    c.capsule(bx, by, bwid, bht, BORDER);
    if done > 0 {
        let fill = (bwid * done as f32 / total.max(1) as f32).max(bht);
        c.capsule(bx, by, fill, bht, PRIMARY);
    }

    // The grid.
    let cols = 5usize;
    let rows = total.div_ceil(cols).max(1);
    let gap = 8.0 * k;
    let (gx, gtop, gbottom) = (24.0 * k, head + 18.0 * k, ph - 46.0 * k);
    let tw = (pw - 2.0 * gx - (cols - 1) as f32 * gap) / cols as f32;
    let th = ((gbottom - gtop - (rows - 1) as f32 * gap) / rows as f32).min(110.0 * k);
    for (i, a) in p.list.iter().enumerate() {
        let (col, row) = ((i % cols) as f32, (i / cols) as f32);
        let (x, y) = (gx + col * (tw + gap), gtop + row * (th + gap));
        let g = got.get(&a.id).copied().unwrap_or_default();
        let open = g.percent >= 100;
        let masked = a.hidden && !open;
        c.rect(x, y, x + tw, y + th, if open { SURFACE_RAISED } else { SURFACE }, 1.0, true);
        c.rect(x, y, x + 3.0 * k, y + th, if open { grade_colour(a.grade) } else { BORDER }, 1.0, true);
        let s = th - 16.0 * k;
        let (ix, iy) = (x + 12.0 * k, y + 8.0 * k);
        c.rect(ix, iy, ix + s, iy + s, BACKGROUND, 1.0, true);
        if masked {
            let qf = font(TITLE_FACE, s * 0.55, 600);
            let qw = c.width("?", qf);
            c.text(ix + (s - qw) / 2.0, iy + s / 2.0, "?", qf, TEXT_MUTED);
        } else {
            c.image(ix, iy, s, &a.icon, p.side, if open { 0.0 } else { 1.0 }, if open { 1.0 } else { 0.45 });
        }
        let tx = ix + s + 12.0 * k;
        let room = x + tw - tx - 22.0 * k;
        c.disc(x + tw - 12.0 * k, y + 12.0 * k, 4.5 * k, grade_colour(a.grade));
        let nf = font(HEAD_FACE, 17.0 * k, 600);
        let name = if masked { "Hidden achievement".to_owned() } else { a.name.clone() };
        let name = c.fitted(&name, nf, room);
        c.text(tx, y + th * 0.28, &name, nf, if open { TEXT } else { TEXT_MUTED });
        let df = font(BODY_FACE, 12.0 * k, 400);
        let detail = if masked { "Keep playing to reveal it.".to_owned() } else { a.detail.clone() };
        let detail = c.fitted(&detail, df, room + 10.0 * k);
        c.text(tx, y + th * 0.53, &detail, df, TEXT_MUTED);
        let sf = font(BODY_FACE, 11.5 * k, 400);
        let line = y + th * 0.79;
        if open {
            let when = if g.when > 0 { format!("Unlocked {}", date(g.when)) } else { "Unlocked".to_owned() };
            c.text(tx, line, &when, sf, SUCCESS);
        } else if a.progressive && g.percent > 0 {
            let bar = (room - 40.0 * k).max(20.0 * k);
            let bh2 = 6.0 * k;
            c.capsule(tx, line - bh2 / 2.0, bar, bh2, BORDER);
            c.capsule(tx, line - bh2 / 2.0, (bar * g.percent as f32 / 100.0).max(bh2), bh2, PRIMARY);
            c.text(tx + bar + 8.0 * k, line, &format!("{}%", g.percent), sf, TEXT);
        } else {
            c.text(tx, line, &format!("{} · Locked", grade_name(a.grade)), sf, TEXT_MUTED);
        }
    }

    // Footer.
    let ff = font(BODY_FACE, 13.0 * k, 400);
    c.text(gx, ph - 22.0 * k, "F5  Close", ff, TEXT_MUTED);
    c.text_right(pw - gx, ph - 22.0 * k, "Kept by larp in achievements\\progress.txt. Your save files are never touched.", ff, TEXT_MUTED);

    let mut px = c.finish();
    for q in &mut px {
        q[3] = (f32::from(q[3]) * PAGE_OPACITY).round() as u8;
    }
    Some((bw, bh, px))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_build_is_hooked() {
        assert!(supported(BUILD_1_0_2_1));
        assert!(supported(&BUILD_1_0_2_1.to_ascii_uppercase()));
        // Same first 16 digits (what other modules compare), a different executable.
        assert!(!supported(&format!("{}{}", &BUILD_1_0_2_1[..16], "0".repeat(48))));
        assert!(!supported(&"0".repeat(64)));
        assert!(!supported(""));
        // An unsupported image: install returns before it reads the image (base 0 would
        // fault), places no hook and starts no worker.
        // SAFETY: the gate returns before `base` is used.
        unsafe { install(&"0".repeat(64), 0) };
        assert!(EVENTS.lock().unwrap().is_none());
    }

    fn pack_in(dir: PathBuf) -> Pack {
        let a = |id, grade, progressive| Achievement {
            id,
            grade,
            hidden: false,
            progressive,
            name: String::new(),
            detail: String::new(),
            icon: Vec::new(),
        };
        Pack { list: vec![a(0, 'P', false), a(1, 'B', false), a(2, 'S', true)], side: 128, game_icon: Vec::new(), dir }
    }

    #[test]
    fn progress_survives_a_second_award_and_a_restart() {
        let dir = std::env::temp_dir().join(format!("larp-achievements-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = pack_in(dir.clone());

        // First run: one unlock, then a second award (progress on another).
        let mut got = load_progress(&p);
        assert!(got.is_empty());
        assert_eq!(apply(&p, &mut got, 1, 100), vec![1]);
        save_progress(&p, &got);
        assert_eq!(apply(&p, &mut got, 2, 40), Vec::<u32>::new());
        save_progress(&p, &got);
        let first_unlock = got[&1].when;

        // Restart: what was saved comes back, and the game's re-awards on a save load
        // change nothing and unlock nothing twice.
        let mut got = load_progress(&p);
        assert_eq!(got[&1].percent, 100);
        assert_eq!(got[&1].when, first_unlock);
        assert_eq!(got[&2].percent, 40);
        assert_eq!(apply(&p, &mut got, 1, 100), Vec::<u32>::new());
        assert_eq!(apply(&p, &mut got, 2, 20), Vec::<u32>::new());
        assert_eq!(got[&2].percent, 40);

        // Finishing the last one unlocks it and then the platinum, and that is kept too.
        assert_eq!(apply(&p, &mut got, 2, 100), vec![2, 0]);
        save_progress(&p, &got);
        let got = load_progress(&p);
        assert!([0, 1, 2].iter().all(|id| got[id].percent == 100));
        assert!(!dir.join("progress.txt.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn grades_ignore_case_and_length() {
        for (field, want) in [("P", 'P'), ("p", 'P'), ("platinum", 'P'), ("silver", 'S'), (" G", 'G'), ("", 'B')] {
            assert_eq!(super::grade_of(field), want, "{field:?}");
        }
    }

    #[test]
    fn dates_are_civil() {
        assert_eq!(super::date(0), "1 Jan 1970");
        assert_eq!(super::date(1_796_774_400), "9 Dec 2026");
    }

    #[test]
    fn only_wav_files_replace_the_chime() {
        assert!(super::is_wav(super::chime()));
        assert!(!super::is_wav(b"ID3 not a wav at all, an mp3 header and some padding bytes"));
        assert!(!super::is_wav(b"RIFF"));
    }

    #[test]
    fn the_chime_is_a_wav() {
        let w = super::chime();
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
    }
}
