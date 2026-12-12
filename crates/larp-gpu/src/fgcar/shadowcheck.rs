//! A capture for working on the vehicle pass away from the title, built with
//! the `diagnostics` feature and off unless `LARP_FG_SHADOW_CHECK=<folder>`:
//! what frame generation is given and what it makes, with the title's
//! sun-shadow mask as it would be taken for it.
//!
//! The mask is the R8 target of `CS_ShadowRenderTiledCascades`, which a frame
//! may dispatch more than once: it is copied to a texture of ours after every
//! such dispatch. Every [`EVERY`], [`FRAMES`] presents in a row are written:
//! the frame and the one generated from it, depth, stencil, motion vectors,
//! the car's distortion field, our copy of the mask (`shadow`) and the title's
//! own texture as it is at the present (`shadowlate`), with a `-info.txt` of
//! the frame's camera. Beside each `.raw` a `.txt` gives width, height, row
//! pitch and DXGI format. The last [`BURSTS`] runs are kept.
//!
//! A copy is written out when it is dropped: `dlssfg` keeps [`Copies`] with
//! the rest of what its list names, until our fence passes that list.
//! `compose_tests` runs the vehicle pass over these files.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;

use crate::host::{HostList, transition};
use crate::resource::HostTexture;

const EVERY: Duration = Duration::from_secs(8);
const FRAMES: u32 = 3;
const BURSTS: u32 = 16;

/// A copy in a read-back buffer, written to the folder when dropped.
struct Pending {
    buffer: ID3D12Resource,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    name: String,
}

// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for Pending {}

impl Drop for Pending {
    fn drop(&mut self) {
        let Some(folder) = folder() else { return };
        let f = self.footprint.Footprint;
        // SAFETY: a live buffer.
        let length = unsafe { self.buffer.GetDesc() }.Width as usize;
        let mut data = std::ptr::null_mut();
        // SAFETY: the list that copies into it has run ([`Copies`]); the
        // mapping spans the buffer.
        if unsafe { self.buffer.Map(0, None, Some(&mut data)) }.is_err() {
            return;
        }
        // SAFETY: `length` is the buffer's size, mapped above.
        let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) }.to_vec();
        // SAFETY: mapped above.
        unsafe { self.buffer.Unmap(0, None) };
        let path = folder.join(&self.name);
        let about = format!("{} {} {} {}\n", f.Width, f.Height, f.RowPitch, f.Format.0);
        std::thread::spawn(move || {
            let written = std::fs::write(path.with_extension("raw"), bytes)
                .and_then(|()| std::fs::write(path.with_extension("txt"), about));
            if let Err(e) = written {
                tracing::warn!("shadow check: {} not written ({e})", path.display());
            }
        });
    }
}

/// The copies of one present: kept until the list they were recorded into
/// has run, and written out when dropped.
pub(crate) struct Copies(#[allow(dead_code)] Vec<Pending>);

#[derive(Default)]
struct State {
    /// The title's mask texture of the last dispatch seen, and our copy of it
    /// (at rest a copy's destination). Copies outgrown stay alive in `old`.
    title: Option<Arc<HostTexture>>,
    ours: Option<ID3D12Resource>,
    old: Vec<ID3D12Resource>,
    /// Dispatches of the shadow pass since the last present.
    dispatches: u32,
    bursts: u32,
    /// Presents still to take of the run in progress.
    left: u32,
    last: Option<Instant>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for State {}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn folder() -> Option<&'static PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let folder = PathBuf::from(std::env::var_os("LARP_FG_SHADOW_CHECK")?);
            match std::fs::create_dir_all(&folder) {
                Ok(()) => {
                    tracing::info!("shadow check: on, writing to {}", folder.display());
                    Some(folder)
                }
                Err(e) => {
                    tracing::warn!("shadow check: off, its folder cannot be made ({e})");
                    None
                }
            }
        })
        .as_ref()
}

pub(crate) fn on() -> bool {
    folder().is_some()
}

/// Whether the dispatch of the program `hash` is one to copy from.
pub(crate) fn wants(hash: &str) -> bool {
    on() && hash.eq_ignore_ascii_case(super::compose::SHADOW_SHADER)
}

/// Copies the mask the pass just wrote, in `list` right after its dispatch
/// (the texture is then in unordered access), to ours.
pub(crate) fn shadow_written(list: &HostList, copy: &Arc<HostTexture>) {
    let texture = &copy.texture;
    if !super::compose::is_mask(texture) {
        return;
    }
    // SAFETY: a live resource.
    let d = unsafe { texture.GetDesc() };
    let mut s = state();
    let fits = s.ours.as_ref().is_some_and(|ours| {
        // SAFETY: a live resource.
        let o = unsafe { ours.GetDesc() };
        (o.Width, o.Height, o.Format) == (d.Width, d.Height, d.Format)
    });
    if !fits {
        let mut like = d;
        like.Alignment = 0;
        like.Flags = D3D12_RESOURCE_FLAG_NONE;
        let Some(new) = crate::dlssfg::texture(&like, D3D12_RESOURCE_STATE_COPY_DEST) else { return };
        if let Some(outgrown) = s.ours.replace(new) {
            s.old.push(outgrown);
        }
    }
    let Some(ours) = s.ours.clone() else { return };
    if copy.rest().is_some() {
        // SAFETY: an open list; the texture is in the state of the use just
        // recorded, and is put back; ours is in its state of rest.
        unsafe {
            list.list.ResourceBarrier(&[transition(
                texture,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            list.list.CopyResource(&ours, texture);
            list.list.ResourceBarrier(&[transition(
                texture,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )]);
        }
    } else {
        let [there, back] = crate::barriers::around(
            texture,
            [0; 6],
            crate::barriers::LAYOUT_UNORDERED_ACCESS,
            crate::barriers::ACCESS_COPY_SOURCE,
        );
        crate::barriers::record_textures(&list.list, &[there]);
        // SAFETY: as above.
        unsafe { list.list.CopyResource(&ours, texture) };
        crate::barriers::record_textures(&list.list, &[back]);
    }
    s.dispatches += 1;
    s.title = Some(copy.clone());
    drop(s);
    list.hold(Box::new(copy.clone()));
}

/// A present whose frame was generated: our textures it used, each with the
/// state it rests in and the subresource to take.
pub(crate) struct Presented<'a> {
    pub textures: &'a [(&'static str, &'a ID3D12Resource, D3D12_RESOURCE_STATES, u32)],
    /// Words on the frame, for the check's reader.
    pub about: String,
}

/// Records, in a list of the layer's own after the generation, the copies of
/// this present if it is one to take. What it returns is kept until that list
/// has run.
pub(crate) fn presented(list: &ID3D12GraphicsCommandList, p: &Presented) -> Option<Copies> {
    let folder = folder()?;
    let host = crate::host::host()?;
    let mut s = state();
    let dispatches = std::mem::take(&mut s.dispatches);
    if s.left == 0 {
        if s.last.is_some_and(|at| at.elapsed() < EVERY) {
            return None;
        }
        s.last = Some(Instant::now());
        s.left = FRAMES;
        s.bursts += 1;
    }
    let tag = format!("b{:02}-f{}", (s.bursts - 1) % BURSTS, FRAMES - s.left);
    s.left -= 1;
    let mut taken = Vec::new();
    let mut keep = |texture: &ID3D12Resource, sub: u32, name: &str| {
        let name = format!("{tag}-{name}");
        match crate::capture::read_back_of(&host.device, list, texture, sub) {
            Some((buffer, footprint)) => taken.push(Pending { buffer, footprint, name }),
            None => tracing::warn!("shadow check: {name} could not be copied"),
        }
    };
    let there = |texture: &ID3D12Resource, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES| {
        if from != to {
            // SAFETY: an open list; the texture is in `from`.
            unsafe { list.ResourceBarrier(&[transition(texture, from, to)]) };
        }
    };
    const SOURCE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;
    for &(name, texture, rest, sub) in p.textures {
        there(texture, rest, SOURCE);
        keep(texture, sub, name);
        there(texture, SOURCE, rest);
    }
    if let Some(ours) = &s.ours {
        there(ours, D3D12_RESOURCE_STATE_COPY_DEST, SOURCE);
        keep(ours, 0, "shadow");
        there(ours, SOURCE, D3D12_RESOURCE_STATE_COPY_DEST);
    }
    if let Some(title) = &s.title {
        let texture = &title.texture;
        if let Some(rest) = title.rest() {
            let rest = D3D12_RESOURCE_STATES(rest as i32);
            there(texture, rest, SOURCE);
            keep(texture, 0, "shadowlate");
            there(texture, SOURCE, rest);
        } else {
            let (to, back) = crate::barriers::bracket(title, crate::barriers::ACCESS_COPY_SOURCE);
            crate::barriers::record_textures(list, &to);
            keep(texture, 0, "shadowlate");
            crate::barriers::record_textures(list, &back);
        }
    }
    drop(s);
    let about = format!("dispatches {dispatches}\n{}\n", p.about);
    let path = folder.join(format!("{tag}-info.txt"));
    if let Err(e) = std::fs::write(&path, about) {
        tracing::warn!("shadow check: {} not written ({e})", path.display());
    }
    Some(Copies(taken))
}
