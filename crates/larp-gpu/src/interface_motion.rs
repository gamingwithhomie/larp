//! The title's interface plane carried to the time of each generated picture.
//!
//! Where the title presents its interface as a plane of its own ([`crate::planes`]), frame generation is given the
//! picture without it, and [`crate::dlssfg`] lays the plane of the frame the generated pictures lead up to over each
//! of them. What the title pins to places in the world (pickup prompts, waypoints, markers over people and cars)
//! then stands where the later frame has it over a scene that is between two frames: whenever the camera moves it
//! steps at the title's rate against a scene shown at twice that or more, and shakes against it.
//!
//! Here such elements are found and shown where they belong at each generated picture's time. Nothing says which
//! pixels of the plane are pinned to the world, so the plane is compared with the one before it: what the camera's
//! own motion between the two frames explains, at some distance, has moved with the world. The title draws such
//! a thing as it is, where the camera sees its point: the whole of it moves by one step between two frames.
//!
//! A tile of the later plane whose content changed is matched against the earlier plane along the line the
//! camera's motion brings its centre from, one step per distance and, where the distances to try are few, more
//! around each (a thing's point is not its tile's centre), and the best step is then fitted to the tile's content
//! within a pixel and a half (`TILES`). A thing's tiles find its step each a little off, or not at all (the inside
//! of a thing of one value, an edge the step can slide along, a line of letters alike): each tile that changed
//! takes the motion most of the tiles around it came by, where that brings its content (`VERIFY`). A thing is
//! carried whole or not at all: matches beside each other by different motions do not stay, a tile things went
//! from changed by no motion unless a match that stayed left it behind (`LEFT`), what changed by no motion spoils
//! the matches and the unchanged tiles it touches, and they what they touch, across the plane (`ROWS`,
//! `COLUMNS`), and where that could not be made sure of, nothing of the frame is carried (`SETTLED`). For each
//! generated picture the matches' content is drawn where that motion has it by then, and taken away from where
//! the later frame has it (`REACH`, `CARRY`).
//!
//! All else of the plane is written as it is: what does not move, what changes in place, what moves by a motion of
//! its own (the map's turning disc, an element that tracks something moving), anything nearer than the search
//! reaches, what the plane's edge cuts, a wide thing of one value (nothing says how its far edge came), a moving
//! element that touches something else that changes, and two things beside each other at different distances.
//! Such elements step as they did before. What is carried is the later frame's, from between its pixels where the
//! step to the picture's time is not a whole one: thin strokes are a little softer on generated pictures.
//!
//! The passes are recorded on [`crate::dlssfg`]'s list, with a root signature, pipelines and a shader-visible heap
//! of their own (as [`crate::mvfg`]'s); the shaders are compiled by `D3DCompile` when the first context is made.
//! A frame whose camera did not move records no pass. The earlier plane is a copy of ours, made at the end of each
//! frame's list.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::host::transition;

const SOURCE: &str = include_str!("interface_motion.hlsl");

/// The side of a tile, in pixels (the shader's TILE).
const TILE: u32 = 16;

/// The most distances tried for a tile, and how many of them stand a pixel apart along the line (the shader's
/// FINE).
const DEPTHS: u32 = 64;
const FINE: u32 = 32;

/// The nearest thing searched for, as one over its distance in the title's units; and the camera's travel between
/// two frames it has to be away by at least, in such travels.
const NEAREST: f64 = 2.0;
const TRAVELS: f64 = 2.5;

/// Pixels the camera's motion has to move some place of the plane by for a frame to be looked at, and the most
/// it may (the shader keeps a motion in 32nds of a pixel, up to 1024 pixels each way).
const MOVES: f64 = 0.25;
const MOVES_MOST: f64 = 1000.0;

/// The most tiles around one a match can land in it from.
const REACH: u32 = 8;

/// A tile that changed costs some thousand reads of the planes: a frame is looked through only where no more
/// than one in this many of its tiles changed. Past that the search stops, and nothing of the frame is carried.
const CHANGED_IN: u32 = 8;

/// Descriptors in one generated picture's table: t0-t4, then u0-u2 (the tiles' textures), u3 (the output) and
/// u4 (the count of tiles that changed).
const TABLE: u32 = 10;
const SRVS: u32 = 5;

/// Tables in our heap, used as a ring: each lasts until its list has run.
const TABLES: u32 = 96;

/// The constants' 32-bit values (`Constants` in the shader).
const CONSTANTS: u32 = 24;

/// The passes, by the shader's PASS number.
const TILES: usize = 0;
const VERIFY: usize = 1;
const LEFT: usize = 2;
const ROWS: usize = 3;
const COLUMNS: usize = 4;
const SETTLED: usize = 5;
const REACHES: usize = 6;
const CARRY: usize = 7;
const PASSES: usize = 8;

/// Times what did not stay is passed on along the rows and then the columns of tiles. A pass reaches as far as
/// its row or column goes, so each pair turns two more corners of what touches; where that was not enough,
/// `SETTLED` has nothing of the frame carried.
const SWEEPS: usize = 2;

/// The most tiles in a row or a column (the shader's LINE).
const LINE: u32 = 1024;

/// The format the carried planes are made in and read through.
pub(crate) const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;

static GIVEN_UP: AtomicBool = AtomicBool::new(false);

/// Whether the plane is carried: on unless `LARP_FG_INTERFACE_MOTION` is `0` (`off`, `false`, `no`), or it was
/// given up for the run ([`give_up`]).
pub(crate) fn wanted() -> bool {
    static OFF: OnceLock<bool> = OnceLock::new();
    let off = *OFF.get_or_init(|| {
        let off = std::env::var("LARP_FG_INTERFACE_MOTION")
            .is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no"));
        if off {
            tracing::info!(
                "frame generation: LARP_FG_INTERFACE_MOTION=0, the interface plane is laid over generated pictures \
                 as the later frame has it"
            );
        }
        off
    });
    !off && !GIVEN_UP.load(Relaxed)
}

/// Not tried again this run: generated pictures get the plane as the later frame has it.
pub(crate) fn give_up(why: &str) {
    if !GIVEN_UP.swap(true, Relaxed) {
        tracing::warn!(
            "frame generation: the interface plane is not carried to the generated pictures' times ({why}); it is \
             laid over them as the later frame has it"
        );
    }
}

/// The description of a texture a plane like `plane`, read through `viewed`, is carried into; None: no plane of
/// that format is carried.
pub(crate) fn target_desc(plane: &D3D12_RESOURCE_DESC, viewed: DXGI_FORMAT) -> Option<D3D12_RESOURCE_DESC> {
    let bytes = matches!(viewed, DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM);
    let whole = plane.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && plane.DepthOrArraySize == 1
        && plane.SampleDesc.Count == 1
        && plane.Width >= u64::from(TILE)
        && plane.Width <= u64::from(LINE * TILE)
        && plane.Height >= TILE
        && plane.Height <= LINE * TILE;
    (bytes && whole).then(|| texture_desc([plane.Width as u32, plane.Height], FORMAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS))
}

/// The camera's motion between the frame before and this one.
pub(crate) struct Camera {
    /// This frame's clip space to the one before's: vectors are rows and the matrix stands to their right.
    pub clip_to_earlier: [[f64; 4]; 4],
    /// A point's depth in clip space, over its distance: `depth[1]` over the distance, less `depth[0]`.
    pub depth: [f64; 2],
    /// How far the camera went, in the title's units.
    pub travel: f64,
}

/// What brings a pixel of this frame's plane (u, v, with centres at halves) and one over the distance of what is
/// there, w, to its pixel in the frame before: rows for x, y and the divisor, each times (u, v, 1, w).
type Bring = [[f64; 4]; 3];

fn bring(camera: &Camera, size: [u32; 2]) -> Bring {
    let m = &camera.clip_to_earlier;
    let [a, b] = camera.depth;
    let (width, height) = (f64::from(size[0]), f64::from(size[1]));
    // A point seen at (x, y) of the screen, at a distance of one over w, is (x, y, b w - a, 1) in clip space up
    // to its scale: its place in the earlier clip space, by u, v, one and w. x = 2u/width - 1, y = 1 - 2v/height.
    let of = |c: usize| {
        [
            2.0 / width * m[0][c],
            -2.0 / height * m[1][c],
            -m[0][c] + m[1][c] + m[3][c] - a * m[2][c],
            b * m[2][c],
        ]
    };
    let (x, y, q) = (of(0), of(1), of(3));
    [
        std::array::from_fn(|i| width / 2.0 * (x[i] + q[i])),
        std::array::from_fn(|i| height / 2.0 * (q[i] - y[i])),
        q,
    ]
}

fn earlier(to: &Bring, p: [f64; 2], w: f64) -> [f64; 2] {
    let at = |row: &[f64; 4]| row[0] * p[0] + row[1] * p[1] + row[2] + row[3] * w;
    let q = at(&to[2]);
    if q <= 1e-6 {
        return [f64::INFINITY; 2];
    }
    [at(&to[0]) / q, at(&to[1]) / q]
}

/// What a frame's search goes by.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    /// The largest w tried.
    w_most: f64,
    /// The longest way a place comes from between w = 0 and `w_most`, in pixels.
    line: f64,
    depths: u32,
    /// Past the fine ones, each offset along the line is this many times the one before; 0: all a step apart.
    grow: f64,
    /// The furthest a place comes from, in pixels.
    most: f64,
}

/// The search for a camera that brings the plane's places as `to` says after going `travel`; None where nothing
/// moves, or the motion is none a picture can be carried by.
fn plan(to: &Bring, size: [u32; 2], travel: f64) -> Option<Plan> {
    if !travel.is_finite() || !to.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    // Nearer than a few of the camera's own steps, a thing passes it between two frames.
    let w_most = if travel > 0.0 { NEAREST.min(1.0 / (TRAVELS * travel)) } else { NEAREST };
    let (width, height) = (f64::from(size[0]), f64::from(size[1]));
    let places = [[8.0, 8.0], [width - 8.0, 8.0], [8.0, height - 8.0], [width - 8.0, height - 8.0], [width / 2.0, height / 2.0]];
    let apart = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let (mut line, mut most) = (0.0f64, 0.0f64);
    for p in places {
        let (far, near) = (earlier(to, p, 0.0), earlier(to, p, w_most));
        line = line.max(apart(near, far));
        most = most.max(apart(far, p)).max(apart(near, p));
    }
    if !line.is_finite() || !most.is_finite() || !(MOVES..=MOVES_MOST).contains(&most) {
        return None;
    }
    let (depths, grow) = if line <= 0.5 {
        (1, 0.0)
    } else if line <= f64::from(DEPTHS - 1) {
        (line.ceil() as u32 + 1, 0.0)
    } else {
        (DEPTHS, (line / f64::from(FINE)).powf(1.0 / f64::from(DEPTHS - 1 - FINE)))
    };
    Some(Plan { w_most, line, depths, grow, most })
}

/// The tiles around one a match can land in it from, for a picture at `time` between the frames.
fn reach(most: f64, time: f64) -> u32 {
    let tile = f64::from(TILE);
    (((1.0 - time) * most + tile) / tile).ceil().clamp(1.0, f64::from(REACH)) as u32
}

/// `Constants` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    size: [u32; 2],
    tiles: [u32; 2],
    to_x: [f32; 4],
    to_y: [f32; 4],
    to_q: [f32; 4],
    w_most: f32,
    line_px: f32,
    depths: u32,
    grow: f32,
    time: f32,
    reach: u32,
    most_changed: u32,
    unused: u32,
}
const _: () = assert!(size_of::<Constants>() == CONSTANTS as usize * 4);

/// The root signature, the pipelines and the heap, made once for the run.
struct Shared {
    root: ID3D12RootSignature,
    pipelines: Vec<ID3D12PipelineState>,
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

fn shared(device: &ID3D12Device) -> Result<&'static Shared, String> {
    static SHARED: OnceLock<Result<Shared, String>> = OnceLock::new();
    SHARED.get_or_init(|| Shared::new(device)).as_ref().map_err(Clone::clone)
}

impl Shared {
    fn new(device: &ID3D12Device) -> Result<Shared, String> {
        let range = |kind, count, at| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: count,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: at,
        };
        let ranges = [
            range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, SRVS, 0),
            range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, TABLE - SRVS, SRVS),
        ];
        let params = [
            crate::host::root_param_constants(0, CONSTANTS),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        // SAFETY: the description points at the live parameters, ranges and sampler; the blob's bytes are used
        // before it is dropped; plain heap creation and queries.
        let (root, views) = unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)
                .map_err(|e| format!("its root signature ({e})"))?;
            let blob = blob.ok_or("its root signature (no blob)")?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature =
                device.CreateRootSignature(0, bytes).map_err(|e| format!("its root signature ({e})"))?;
            let views: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: TABLE * TABLES,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| format!("its heap ({e})"))?;
            (root, views)
        };
        let started = std::time::Instant::now();
        let mut pipelines = Vec::with_capacity(PASSES);
        for pass in 0..PASSES {
            let source = format!("#define PASS {pass}\n{SOURCE}");
            let code = crate::host::compile(&source, windows::core::s!("main"), windows::core::s!("cs_5_1"))
                .map_err(|e| format!("its pass {pass} did not compile ({e})"))?;
            // SAFETY: the description points at the live code and root signature through the call.
            let pso = unsafe {
                device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                })
            }
            .map_err(|e| format!("its pass {pass}'s pipeline ({e})"))?;
            pipelines.push(pso);
        }
        tracing::info!(
            ms = started.elapsed().as_millis() as u64,
            "frame generation: the interface plane is carried to the generated pictures' times ({PASSES} passes \
             compiled; LARP_FG_INTERFACE_MOTION=0 lays it over them as the later frame has it)"
        );
        // SAFETY: plain queries of a live heap and device.
        unsafe {
            Ok(Shared {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                root,
                pipelines,
                next: AtomicU32::new(0),
            })
        }
    }
}

fn texture_desc(size: [u32; 2], format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0].max(1)),
        Height: size[1].max(1),
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: flags,
        ..Default::default()
    }
}

fn make_resource(
    device: &ID3D12Device,
    desc: &D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
    what: &str,
) -> Result<ID3D12Resource, String> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a resource.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made) }
        .map_err(|e| format!("{what} could not be made ({e})"))?;
    let made = made.ok_or_else(|| format!("{what} could not be made"))?;
    crate::hostmem::committed(crate::hostmem::Pool::FrameGen, &heap, &made);
    crate::residency::set_resource(device, &made, crate::residency::Priority::Critical);
    Ok(made)
}

/// The state our copy of the earlier plane rests in: a shader's read outside the pixel stage.
const EARLIER_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

/// The state the tiles' textures rest in.
const TILES_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

/// The formats of a tile's state or motion (one a shader may read and write in one pass on every card), and of
/// four of them.
const MATCHES: DXGI_FORMAT = DXGI_FORMAT_R32_UINT;
const LANDING: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_UINT;

/// What carries planes of one size and format.
pub(crate) struct Context {
    size: [u32; 2],
    /// The plane's own format, and the one it is read through.
    format: DXGI_FORMAT,
    viewed: DXGI_FORMAT,
    tiles: [u32; 2],
    /// Our copy of the plane of the frame before.
    earlier: ID3D12Resource,
    /// Per tile: the motion it found for itself (after `VERIFY`: which rows of tiles hold a match); its state,
    /// or the motion it is carried by; and what it is without a motion and how well its content says one (after
    /// `VERIFY`: the motions that land in it).
    matched: ID3D12Resource,
    kept: ID3D12Resource,
    landing: ID3D12Resource,
    /// In its one texel: the tiles that changed, counted by `TILES` and set to none again by `SETTLED`.
    changes: ID3D12Resource,
    /// The title's frame `earlier` holds the plane of; 0: none.
    copied: AtomicU64,
}

// SAFETY: D3D12 objects are free-threaded; the frame number is atomic.
unsafe impl Send for Context {}
// SAFETY: as above.
unsafe impl Sync for Context {}

impl Context {
    /// A context for planes like `plane`, read through `viewed`.
    pub(crate) fn make(device: &ID3D12Device, plane: &ID3D12Resource, viewed: DXGI_FORMAT) -> Result<Context, String> {
        // SAFETY: a live resource.
        let mut desc = unsafe { plane.GetDesc() };
        if target_desc(&desc, viewed).is_none() {
            return Err(format!("a plane of {}x{} in format {} is not carried", desc.Width, desc.Height, viewed.0));
        }
        shared(device)?;
        let size = [desc.Width as u32, desc.Height];
        let tiles = [size[0].div_ceil(TILE), size[1].div_ceil(TILE)];
        let format = desc.Format;
        // As the plane, less what only its own use needs: written by copies, read by the passes.
        desc.Alignment = 0;
        desc.Flags = D3D12_RESOURCE_FLAG_NONE;
        let earlier = make_resource(device, &desc, EARLIER_REST, "the interface plane before")?;
        let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let per_tile = |format, what| make_resource(device, &texture_desc(tiles, format, uav), TILES_REST, what);
        Ok(Context {
            size,
            format,
            viewed,
            tiles,
            earlier,
            matched: per_tile(MATCHES, "the tiles' own matches")?,
            kept: per_tile(MATCHES, "the tiles' kept matches")?,
            landing: per_tile(LANDING, "the tiles' landing motions")?,
            changes: make_resource(device, &texture_desc([1, 1], MATCHES, uav), TILES_REST, "the count of tiles that changed")?,
            copied: AtomicU64::new(0),
        })
    }

    /// Whether the context is for planes like `plane`, read through `viewed`.
    pub(crate) fn fits(&self, plane: &ID3D12Resource, viewed: DXGI_FORMAT) -> bool {
        // SAFETY: a live resource.
        let desc = unsafe { plane.GetDesc() };
        (desc.Width, desc.Height, desc.Format, viewed) == (u64::from(self.size[0]), self.size[1], self.format, self.viewed)
    }

    /// Records on `list` the plane `later`, the title's frame `frame`'s, carried into `outputs`: the times of as
    /// many pictures at even steps between the frame before and it. `camera`: the camera's motion from that frame,
    /// where the frame before was the one generated to last. `later` and the outputs ([`target_desc`]'s) are in
    /// the state `rest`, and left in it; `later` becomes the plane before. Ok(true): the outputs were written;
    /// Ok(false): nothing moves, or there is no frame before to go by, and they are as they were. Err: what failed.
    pub(crate) fn carry(
        &self,
        list: &ID3D12GraphicsCommandList,
        later: &ID3D12Resource,
        outputs: &[ID3D12Resource],
        rest: D3D12_RESOURCE_STATES,
        camera: Option<&Camera>,
        frame: u64,
    ) -> Result<bool, String> {
        let host = crate::host::host().ok_or("no host device")?;
        let motion = camera.map(|camera| (bring(camera, self.size), camera.travel));
        self.record(&host.device, list, later, outputs, rest, motion.as_ref(), frame)
    }

    /// As [`Self::carry`], on `device`, by what brings this frame's pixels to the frame before's and how far the
    /// camera went.
    #[allow(clippy::too_many_arguments)]
    fn record(
        &self,
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        later: &ID3D12Resource,
        outputs: &[ID3D12Resource],
        rest: D3D12_RESOURCE_STATES,
        motion: Option<&(Bring, f64)>,
        frame: u64,
    ) -> Result<bool, String> {
        let shared = shared(device)?;
        if !self.fits(later, self.viewed) {
            return Err("the plane does not fit the context".to_owned());
        }
        // The plane before is the frame before's.
        let copied = self.copied.load(Relaxed);
        let follows = copied != 0 && copied + 1 == frame;
        let found = motion
            .filter(|_| follows && !outputs.is_empty())
            .and_then(|(to, travel)| plan(to, self.size, *travel).map(|plan| (to, plan)));
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let mut later_in = rest;
        if let Some((to, plan)) = &found {
            let count = outputs.len();
            let single = |row: &[f64; 4]| row.map(|v| v as f32);
            let base = Constants {
                size: self.size,
                tiles: self.tiles,
                to_x: single(&to[0]),
                to_y: single(&to[1]),
                to_q: single(&to[2]),
                w_most: plan.w_most as f32,
                line_px: plan.line as f32,
                depths: plan.depths,
                grow: plan.grow as f32,
                time: 0.0,
                reach: reach(plan.most, 0.0),
                most_changed: self.tiles[0] * self.tiles[1] / CHANGED_IN,
                unused: 0,
            };
            // The tables: one per generated picture, alike but for the output.
            let first = shared.next.fetch_add(count as u32, Relaxed);
            let srv = |resource: &ID3D12Resource, format: DXGI_FORMAT, at: D3D12_CPU_DESCRIPTOR_HANDLE| {
                let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: format,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1, ..Default::default() },
                    },
                };
                // SAFETY: a live resource and a slot of our heap.
                unsafe { device.CreateShaderResourceView(resource, Some(&desc), at) };
            };
            let uav = |resource: &ID3D12Resource, format: DXGI_FORMAT, at: D3D12_CPU_DESCRIPTOR_HANDLE| {
                let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format: format,
                    ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 } },
                };
                // SAFETY: a live resource and a slot of our heap.
                unsafe { device.CreateUnorderedAccessView(resource, None::<&ID3D12Resource>, Some(&desc), at) };
            };
            let mut tables = Vec::with_capacity(count);
            for (k, output) in outputs.iter().enumerate() {
                let slot = (first + k as u32) % TABLES * TABLE;
                let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: shared.cpu + ((slot + at) * shared.step) as usize };
                srv(&self.earlier, self.viewed, cpu(0));
                srv(later, self.viewed, cpu(1));
                srv(&self.matched, MATCHES, cpu(2));
                srv(&self.kept, MATCHES, cpu(3));
                srv(&self.landing, LANDING, cpu(4));
                uav(&self.matched, MATCHES, cpu(5));
                uav(&self.kept, MATCHES, cpu(6));
                uav(&self.landing, LANDING, cpu(7));
                uav(output, FORMAT, cpu(8));
                uav(&self.changes, MATCHES, cpu(9));
                tables.push(D3D12_GPU_DESCRIPTOR_HANDLE { ptr: shared.gpu + u64::from(slot * shared.step) });
            }
            // A group of the tiles' own passes (`TILES`, `VERIFY`) is a tile; of the others, eight by eight of
            // what they write.
            let eights = |s: [u32; 2]| [s[0].div_ceil(8), s[1].div_ceil(8)];
            // SAFETY: an open list; our heap, root signature and pipelines, live for the run; tables written
            // above; resources that live at least as long as the list (the context's and the caller's, both
            // kept by the caller until its lists have run), each in the state the barriers before it leave.
            unsafe {
                let dispatch = |pass: usize, table: D3D12_GPU_DESCRIPTOR_HANDLE, c: &Constants, groups: [u32; 2]| {
                    list.SetPipelineState(&shared.pipelines[pass]);
                    list.SetComputeRoot32BitConstants(0, CONSTANTS, (c as *const Constants).cast(), 0);
                    list.SetComputeRootDescriptorTable(1, table);
                    list.Dispatch(groups[0], groups[1], 1);
                };
                let mut before = vec![transition(later, rest, read)];
                before.extend(outputs.iter().map(|output| transition(output, rest, write)));
                list.ResourceBarrier(&before);
                later_in = read;
                list.SetDescriptorHeaps(&[Some(shared.views.clone())]);
                list.SetComputeRootSignature(&shared.root);
                // What each tile came by goes into the matches, and what it is without, beside what lands in
                // it; what most around it came by, where that brings it, into the kept matches.
                dispatch(TILES, tables[0], &base, self.tiles);
                list.ResourceBarrier(&[transition(&self.matched, write, read), transition(&self.landing, write, read)]);
                dispatch(VERIFY, tables[0], &base, self.tiles);
                // A pass that reads what the one before wrote through the same kind of view comes after it (a
                // borrowed pointer; the barrier never releases it).
                let after = |resource: &ID3D12Resource| D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                            pResource: std::mem::transmute_copy(resource),
                        }),
                    },
                };
                // The passes from here to the columns' last read and write the kept matches in place, and the
                // rows' say in the matches which of them hold one.
                list.ResourceBarrier(&[
                    after(&self.kept),
                    transition(&self.matched, read, write),
                    transition(&self.landing, read, write),
                ]);
                dispatch(LEFT, tables[0], &base, eights(self.tiles));
                list.ResourceBarrier(&[after(&self.kept)]);
                for _ in 0..SWEEPS {
                    dispatch(ROWS, tables[0], &base, [1, self.tiles[1]]);
                    list.ResourceBarrier(&[after(&self.kept), after(&self.matched)]);
                    dispatch(COLUMNS, tables[0], &base, [self.tiles[0], 1]);
                    list.ResourceBarrier(&[after(&self.kept)]);
                }
                // Whether all is settled goes into the matches after what the rows said there, and by the
                // tiles' count of those that changed.
                list.ResourceBarrier(&[transition(&self.kept, write, read), after(&self.changes)]);
                dispatch(SETTLED, tables[0], &base, eights(self.tiles));
                list.ResourceBarrier(&[transition(&self.matched, write, read)]);
                for (k, &table) in tables.iter().enumerate() {
                    let time = (k + 1) as f64 / (count + 1) as f64;
                    let c = Constants { time: time as f32, reach: reach(plan.most, time), ..base };
                    dispatch(REACHES, table, &c, eights(self.tiles));
                    list.ResourceBarrier(&[transition(&self.landing, write, read)]);
                    dispatch(CARRY, table, &c, eights(self.size));
                    list.ResourceBarrier(&[transition(&self.landing, read, write)]);
                }
                let mut after = vec![transition(&self.matched, read, write), transition(&self.kept, read, write)];
                after.extend(outputs.iter().map(|output| transition(output, write, rest)));
                list.ResourceBarrier(&after);
            }
        }
        // SAFETY: an open list; the caller's plane and our copy, in the states named.
        unsafe {
            list.ResourceBarrier(&[
                transition(later, later_in, D3D12_RESOURCE_STATE_COPY_SOURCE),
                transition(&self.earlier, EARLIER_REST, D3D12_RESOURCE_STATE_COPY_DEST),
            ]);
            list.CopyResource(&self.earlier, later);
            list.ResourceBarrier(&[
                transition(later, D3D12_RESOURCE_STATE_COPY_SOURCE, rest),
                transition(&self.earlier, D3D12_RESOURCE_STATE_COPY_DEST, EARLIER_REST),
            ]);
        }
        self.copied.store(frame, Relaxed);
        Ok(found.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type M4 = [[f64; 4]; 4];

    fn mul(a: &M4, b: &M4) -> M4 {
        std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
    }

    /// A camera at `at`, turned by `yaw` about its up axis and then `pitch` about its right one: the world to its
    /// space, vectors as rows.
    fn from_world(yaw: f64, pitch: f64, at: [f64; 3]) -> M4 {
        let (cy, sy, cp, sp) = (yaw.cos(), yaw.sin(), pitch.cos(), pitch.sin());
        let right = [cy, 0.0, -sy];
        let up = [sy * sp, cp, cy * sp];
        let back = [sy * cp, -sp, cy * cp];
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        [
            [right[0], up[0], back[0], 0.0],
            [right[1], up[1], back[1], 0.0],
            [right[2], up[2], back[2], 0.0],
            [-dot(at, right), -dot(at, up), -dot(at, back), 1.0],
        ]
    }

    fn to_world(yaw: f64, pitch: f64, at: [f64; 3]) -> M4 {
        let m = from_world(yaw, pitch, at);
        [
            [m[0][0], m[1][0], m[2][0], 0.0],
            [m[0][1], m[1][1], m[2][1], 0.0],
            [m[0][2], m[1][2], m[2][2], 0.0],
            [at[0], at[1], at[2], 1.0],
        ]
    }

    const NEAR: f64 = 0.1;
    const FAR: f64 = 1500.0;
    const SX: f64 = 0.974;
    const SY: f64 = 1.732;

    /// Depth from one at the near plane to none at the far one, as the title has it.
    fn depth() -> [f64; 2] {
        [NEAR / (FAR - NEAR), NEAR * FAR / (FAR - NEAR)]
    }

    fn to_clip() -> M4 {
        let [a, b] = depth();
        [[SX, 0.0, 0.0, 0.0], [0.0, SY, 0.0, 0.0], [0.0, 0.0, a, -1.0], [0.0, 0.0, b, 0.0]]
    }

    fn from_clip() -> M4 {
        let [a, b] = depth();
        [[1.0 / SX, 0.0, 0.0, 0.0], [0.0, 1.0 / SY, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0 / b], [0.0, 0.0, -1.0, a / b]]
    }

    type Pose = (f64, f64, [f64; 3]);

    fn camera(now: Pose, before: Pose) -> Camera {
        let clip_to_earlier = mul(
            &mul(&mul(&from_clip(), &to_world(now.0, now.1, now.2)), &from_world(before.0, before.1, before.2)),
            &to_clip(),
        );
        let travel = (0..3).map(|i| (now.2[i] - before.2[i]).powi(2)).sum::<f64>().sqrt();
        Camera { clip_to_earlier, depth: depth(), travel }
    }

    /// The pixel a camera sees a point of the world at, and the point's distance.
    fn seen(pose: Pose, point: [f64; 3], size: [u32; 2]) -> ([f64; 2], f64) {
        let m = mul(&from_world(pose.0, pose.1, pose.2), &to_clip());
        let clip: [f64; 4] = std::array::from_fn(|j| point[0] * m[0][j] + point[1] * m[1][j] + point[2] * m[2][j] + m[3][j]);
        let (x, y) = (clip[0] / clip[3], clip[1] / clip[3]);
        ([(x + 1.0) / 2.0 * f64::from(size[0]), (1.0 - y) / 2.0 * f64::from(size[1])], clip[3])
    }

    const SIZE: [u32; 2] = [2560, 1440];

    #[test]
    fn a_camera_that_did_not_move_brings_each_pixel_from_itself() {
        let pose = (0.3, -0.1, [4.0, 2.0, -7.0]);
        let to = bring(&camera(pose, pose), SIZE);
        for p in [[0.5, 0.5], [1280.0, 720.0], [2559.5, 1439.5], [37.25, 900.75]] {
            for w in [0.0, 0.01, 2.0] {
                let from = earlier(&to, p, w);
                assert!((from[0] - p[0]).abs() < 1e-6 && (from[1] - p[1]).abs() < 1e-6, "{p:?} at {w}: {from:?}");
            }
        }
        assert_eq!(plan(&to, SIZE, 0.0), None);
    }

    #[test]
    fn a_point_of_the_world_is_brought_from_where_the_earlier_camera_saw_it() {
        let before = (0.10, 0.02, [1.0, 1.7, 3.0]);
        let now = (0.14, 0.01, [1.2, 1.7, 2.6]);
        let to = bring(&camera(now, before), SIZE);
        for point in [[2.0, 1.0, -20.0], [-6.0, 4.0, -55.0], [0.5, 1.5, -3.0], [30.0, -2.0, -400.0]] {
            let (here, distance) = seen(now, point, SIZE);
            let (there, _) = seen(before, point, SIZE);
            let from = earlier(&to, here, 1.0 / distance);
            assert!(
                (from[0] - there[0]).abs() < 1e-6 && (from[1] - there[1]).abs() < 1e-6,
                "{point:?}: brought from {from:?}, seen at {there:?}"
            );
        }
    }

    #[test]
    fn a_turn_alone_is_one_motion_at_every_distance() {
        let to = bring(&camera((0.035, 0.0, [0.0; 3]), (0.0, 0.0, [0.0; 3])), SIZE);
        let p = [1280.0, 720.0];
        let (far, near) = (earlier(&to, p, 0.0), earlier(&to, p, NEAREST));
        assert!((far[0] - near[0]).abs() < 1e-9 && (far[1] - near[1]).abs() < 1e-9);
        // 0.035 radians at the centre of a picture 2560 wide with this lens: 43.6 pixels.
        assert!((far[0] - p[0]).abs() > 43.0 && (far[0] - p[0]).abs() < 44.5, "{far:?}");
        let plan = plan(&to, SIZE, 0.0).unwrap();
        assert_eq!((plan.depths, plan.grow), (1, 0.0));
        assert!(plan.most > 43.0);
    }

    #[test]
    fn the_search_is_a_pixel_apart_where_it_is_short_and_widens_where_it_is_long() {
        let still = (0.0, 0.0, [0.0; 3]);
        // A step sideways: places come from along a line as long as their nearness.
        let short = plan(&bring(&camera((0.0, 0.0, [0.004, 0.0, 0.0]), still), SIZE), SIZE, 0.004).unwrap();
        assert_eq!(short.w_most, NEAREST);
        assert!(short.depths > 2 && short.depths < DEPTHS, "{short:?}");
        assert_eq!(short.grow, 0.0);
        assert!((f64::from(short.depths - 1) - short.line).abs() < 1.0);
        let long = plan(&bring(&camera((0.0, 0.0, [0.3, 0.0, 0.0]), still), SIZE), SIZE, 0.3).unwrap();
        // Nothing nearer than two and a half such steps is searched for.
        assert!((long.w_most - 1.0 / (TRAVELS * 0.3)).abs() < 1e-12);
        assert_eq!(long.depths, DEPTHS);
        // The last of the widening offsets is the line's end.
        let last = f64::from(FINE) * long.grow.powi((DEPTHS - 1 - FINE) as i32);
        assert!((last - long.line).abs() < 1e-6 * long.line, "{last} of {}", long.line);
    }

    #[test]
    fn a_camera_that_is_no_camera_is_not_searched_by() {
        let mut broken = camera((0.02, 0.0, [0.0; 3]), (0.0, 0.0, [0.0; 3]));
        broken.clip_to_earlier[1][1] = f64::NAN;
        assert_eq!(plan(&bring(&broken, SIZE), SIZE, 0.0), None);
        let to = bring(&camera((0.02, 0.0, [0.0; 3]), (0.0, 0.0, [0.0; 3])), SIZE);
        assert_eq!(plan(&to, SIZE, f64::INFINITY), None);
    }

    #[test]
    fn a_match_reaches_as_far_as_it_has_still_to_go() {
        assert_eq!(reach(0.0, 0.5), 1);
        assert_eq!(reach(40.0, 0.5), 3);
        assert_eq!(reach(40.0, 0.75), 2);
        assert_eq!(reach(4000.0, 0.5), REACH);
    }

    #[test]
    fn only_planes_of_four_bytes_a_pixel_are_carried() {
        let plane = |format| texture_desc([2560, 1440], format, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET);
        let made = target_desc(&plane(DXGI_FORMAT_B8G8R8A8_TYPELESS), DXGI_FORMAT_B8G8R8A8_UNORM).unwrap();
        assert_eq!((made.Width, made.Height, made.Format, made.Flags), (2560, 1440, FORMAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS));
        assert!(target_desc(&plane(DXGI_FORMAT_R8G8B8A8_UNORM), DXGI_FORMAT_R8G8B8A8_UNORM).is_some());
        assert!(target_desc(&plane(DXGI_FORMAT_R10G10B10A2_UNORM), DXGI_FORMAT_R10G10B10A2_UNORM).is_none());
        assert!(target_desc(&plane(DXGI_FORMAT_R16G16B16A16_FLOAT), DXGI_FORMAT_R16G16B16A16_FLOAT).is_none());
    }

    const SMALL: [u32; 2] = [640, 368];
    const MARKER: [f64; 2] = [200.3, 180.6];

    /// A part of a plane: its values at a place, their colours weighted by their alpha.
    type Layer<'a> = &'a dyn Fn([f64; 2]) -> [f64; 4];

    fn nothing(_: [f64; 2]) -> [f64; 4] {
        [0.0; 4]
    }

    /// A marker's values at `d` from its centre: a ring around a dot, with a bar to one side.
    fn marker(d: [f64; 2]) -> [f64; 4] {
        let r = d[0].hypot(d[1]);
        let ring = 1.0 - (r - 9.0).abs() / 2.5;
        let dot = 1.0 - r / 3.0;
        let bar = (2.0 - d[1].abs()).min(d[0] - 3.0).min(9.0 - d[0]);
        let a = ring.max(dot).max(bar).clamp(0.0, 1.0);
        [a, 0.8 * a, 0.2 * a, a]
    }

    /// The marker with a word under it: six letters of thin strokes, an upright one each and a level one at one
    /// of three heights.
    fn marker_and_word(d: [f64; 2]) -> [f64; 4] {
        let stroke = |across: f64, along: f64, length: f64| (1.3 - across.abs()).min(length - along.abs()).clamp(0.0, 1.0);
        let word = (0..6)
            .map(|i| {
                let x = d[0] + 15.0 - 6.0 * f64::from(i);
                let y = d[1] - 22.0;
                stroke(x, y, 4.5).max(stroke(y - f64::from(i % 3) * 3.5 + 3.5, x - 2.0, 2.0))
            })
            .fold(0.0, f64::max);
        let m = marker(d);
        if word > m[3] { [word; 4] } else { m }
    }

    /// A panel the scene shows through.
    fn panel(x: std::ops::Range<f64>, y: std::ops::Range<f64>) -> impl Fn([f64; 2]) -> [f64; 4] {
        move |p| if x.contains(&p[0]) && y.contains(&p[1]) { [0.025, 0.025, 0.025, 0.5] } else { [0.0; 4] }
    }

    /// An interface that stays, away from the marker: a panel, and rows of dots as text.
    fn aside(p: [f64; 2]) -> [f64; 4] {
        let (x, y) = (p[0] as u32, p[1] as u32);
        let dotted = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)).wrapping_mul(2_246_822_519) >> 31 == 1;
        if (400..600).contains(&x) && (120..176).contains(&y) && dotted {
            return [1.0; 4];
        }
        panel(400.0..600.0, 40.0..100.0)(p)
    }

    /// A panel pinned to the world, of one value within its edges.
    fn block(d: [f64; 2]) -> [f64; 4] {
        let a = (60.0 - d[0].abs()).min(40.0 - d[1].abs()).clamp(0.0, 1.0);
        [0.1 * a, 0.4 * a, 0.56 * a, 0.8 * a]
    }

    /// A line of `letters` letters of thin strokes from the thing's centre on, in a dark box the scene shows
    /// through where `boxed`.
    fn line_of_text(letters: u32, boxed: bool) -> impl Fn([f64; 2]) -> [f64; 4] {
        move |d| {
            let stroke = |across: f64, along: f64, length: f64| (1.3 - across.abs()).min(length - along.abs()).clamp(0.0, 1.0);
            let text = (0..letters)
                .map(|i| {
                    let (x, y) = (d[0] - 14.0 - 9.0 * f64::from(i), d[1]);
                    stroke(x, y, 5.0).max(stroke(y - f64::from((i * 7 + i / 3) % 3) * 4.0 + 4.0, x - 2.5, 2.5))
                })
                .fold(0.0, f64::max);
            let long = 24.0 + 9.0 * f64::from(letters);
            let inside = if boxed { d[0].min(long - d[0]).min(15.0 - d[1].abs()).clamp(0.0, 1.0) } else { 0.0 };
            std::array::from_fn(|i| text + if i == 3 { 0.6 * inside * (1.0 - text) } else { 0.0 })
        }
    }

    /// A disc pinned to the world, of one value within its rim.
    fn disc(d: [f64; 2]) -> [f64; 4] {
        let a = (32.0 - d[0].hypot(d[1])).clamp(0.0, 1.0);
        [0.9 * a, 0.3 * a, 0.1 * a, a]
    }

    /// A dot that stays, `a` of it there.
    fn dot(at: [f64; 2], a: f64) -> impl Fn([f64; 2]) -> [f64; 4] {
        move |p| [a * (4.0 - (p[0] - at[0]).hypot(p[1] - at[1])).clamp(0.0, 1.0); 4]
    }

    /// A row of like icons, as far apart as the turn of the scene that has them moves the plane.
    fn icons(count: u32) -> impl Fn([f64; 2]) -> [f64; 4] {
        move |p| {
            let a = (0..count)
                .map(|i| (5.0 - (p[0] - 150.0 - 14.5 * f64::from(i)).hypot(p[1] - 180.0)).clamp(0.0, 1.0))
                .fold(0.0, f64::max);
            [a; 4]
        }
    }

    /// A plane's bytes: `thing` over `under`, `d` giving each pixel's place from the thing's centre.
    fn plane_bytes(under: Layer, thing: Layer, d: impl Fn([f64; 2]) -> [f64; 2]) -> Vec<u8> {
        let mut bytes = vec![0u8; (SMALL[0] * SMALL[1] * 4) as usize];
        for y in 0..SMALL[1] {
            for x in 0..SMALL[0] {
                let p = [f64::from(x) + 0.5, f64::from(y) + 0.5];
                let (below, above) = (under(p), thing(d(p)));
                let texel: [u8; 4] = std::array::from_fn(|i| ((above[i] + below[i] * (1.0 - above[3])) * 255.0).round() as u8);
                bytes[((y * SMALL[0] + x) * 4) as usize..][..4].copy_from_slice(&texel);
            }
        }
        bytes
    }

    /// Two frames of a plane with a thing pinned to the world, `w` away and at `at` in the later one, and what is
    /// asked of the pictures between them. The thing is drawn as the title draws such things: its own shape,
    /// where the camera sees its place.
    struct Scene<'a> {
        what: &'a str,
        pose: Pose,
        w: f64,
        at: [f64; 2],
        under: Layer<'a>,
        /// What stayed in the frame before, where that is something else.
        under_before: Option<Layer<'a>>,
        thing: Layer<'a>,
        /// The pixels of a picture that may be more than 40 of 255 from the thing where it belongs; none: the
        /// plane is left as it is, every value of it.
        carried: Option<usize>,
    }

    fn scene<'a>(
        what: &'a str,
        pose: Pose,
        w: f64,
        at: [f64; 2],
        under: Layer<'a>,
        thing: Layer<'a>,
        carried: Option<usize>,
    ) -> Scene<'a> {
        Scene { what, pose, w, at, under, under_before: None, thing, carried }
    }

    #[test]
    #[ignore = "requires a D3D12 device"]
    fn a_thing_is_carried_whole_or_the_plane_is_left_as_it_is_on_hardware() {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
        use windows::core::Interface;

        let still = (0.0, 0.0, [0.0; 3]);
        // A turn moves a thing alike at every distance; a step to the side moves one five units away by one over
        // five of what it moves one at one unit (a line of 125 pixels to search), and alike all over the plane.
        let turn = (0.04, 0.0, [0.0; 3]);
        let wide = (0.12, 0.0, [0.0; 3]);
        let step = (0.0, 0.0, [0.2, 0.0, 0.0]);
        // A slow turn up and aside moves the plane's middle by less than its sides: by a pixel and more over
        // the length of a line of text.
        let slow = (0.012, 0.004, [0.0; 3]);
        let middle = [320.3, 180.6];
        let (under_marker, beside_marker) = (panel(100.0..400.0, 100.0..260.0), panel(120.0..215.0, 150.0..212.0));
        let (four, five) = (icons(4), icons(5));
        let (prompt, label) = (line_of_text(34, true), line_of_text(42, false));
        let (appears, fades, faded) = (dot([96.0, 180.0], 1.0), dot([230.0, 181.0], 1.0), dot([230.0, 181.0], 0.4));
        // The interface that stays, with a light at its panel's side.
        let light = |a: f64| {
            move |p: [f64; 2]| {
                let (above, below) = (dot([392.0, 70.0], a)(p), aside(p));
                std::array::from_fn(|i| above[i] + below[i] * (1.0 - above[3]))
            }
        };
        let (lit, unlit) = (light(1.0), light(0.3));
        // Another marker beside the first, in tiles of its own: nearer the camera, it comes from further away.
        let beside = [248.3, 180.6];
        let came = earlier(&bring(&camera(step, still), SMALL), beside, 0.4);
        let nearer = |p: [f64; 2]| marker([p[0] - beside[0], p[1] - beside[1]]);
        let nearer_before = move |p: [f64; 2]| marker([p[0] - came[0], p[1] - came[1]]);
        // Dots over 140 of the plane's 920 tiles, far from the marker, others in each frame.
        let dots = |seed: u32| {
            move |p: [f64; 2]| {
                let (x, y) = (p[0] as u32, p[1] as u32);
                let dotted = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503) ^ seed).wrapping_mul(2_246_822_519) >> 31 == 1;
                if (96..544).contains(&x) && (256..336).contains(&y) && dotted { [1.0; 4] } else { [0.0; 4] }
            }
        };
        let (dots_before, dots_now) = (dots(0), dots(0x9E37_79B9));
        let scenes = [
            scene("a turn", turn, 0.0, MARKER, &aside, &marker, Some(6)),
            scene("a step aside", step, 0.2, MARKER, &aside, &marker, Some(8)),
            scene("a word under it", turn, 0.0, middle, &aside, &marker_and_word, Some(12)),
            // What the marker moves over stays, and is whole again where the marker was.
            scene("over a panel", turn, 0.0, MARKER, &under_marker, &marker, Some(4)),
            scene("over a panel, a wide turn", wide, 0.0, [300.3, 180.6], &under_marker, &marker, Some(44)),
            // The inside of a thing of one value moves with its rim.
            scene("a disc of one value", turn, 0.0, MARKER, &nothing, &disc, Some(8)),
            // Letters much alike match a letter or two along as well, each tile for itself.
            scene("a line of text in a box", step, 0.2, [150.3, 180.6], &nothing, &prompt, Some(100)),
            // Its tiles do not all say how far it came each way (an edge does not say how far along itself), and
            // the camera's motion gives each of them another step: the thing moves by one.
            scene("a line of text in a box, a slow turn", slow, 0.0, [150.3, 100.6], &nothing, &prompt, Some(8)),
            // What changes in place far from the marker spoils the interface it touches, all of it, and no more.
            Scene { under_before: Some(&lit), ..scene("a light goes out by the interface", turn, 0.0, MARKER, &unlit, &marker, Some(6)) },
            // A thing is carried whole or not at all: here the panel's edge under the marker's rim changes in
            // one of its tiles by no motion,
            scene("over a panel's edge", turn, 0.0, MARKER, &beside_marker, &marker, None),
            // here a dot appears at the far end of a long line of text,
            Scene { under_before: Some(&nothing), ..scene("a dot appears at a line's end", step, 0.2, [120.3, 180.6], &appears, &label, None) },
            // here another beside it came by a motion of its own,
            Scene {
                under_before: Some(&nearer_before),
                ..scene("another beside it, nearer the camera", step, 0.2, MARKER, &nearer, &marker, None)
            },
            // here more of the plane changed than a frame is looked through for,
            Scene { under_before: Some(&dots_before), ..scene("much of the plane changes", turn, 0.0, MARKER, &dots_now, &marker, None) },
            // here something beside the marker fades,
            Scene { under_before: Some(&fades), ..scene("a dot fades beside it", turn, 0.0, MARKER, &faded, &marker, None) },
            // here the plane's edge cuts the marker,
            scene("at the plane's edge", turn, 0.0, [634.3, 180.6], &nothing, &marker, None),
            // and here nothing says how the far edge of a wide thing of one value came: such an edge is as one
            // that grows from a thing that stays.
            scene("a panel of one value", turn, 0.0, middle, &nothing, &block, None),
            // The new icon is as the one beside it, which stands where the turn would have brought it from.
            Scene { under_before: Some(&four), ..scene("a like icon appears", turn, 0.0, MARKER, &five, &nothing, None) },
        ];

        let rest = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        let pitch = SMALL[0] * 4;
        let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: FORMAT, Width: SMALL[0], Height: SMALL[1], Depth: 1, RowPitch: pitch },
        };
        // SAFETY: plain creation, recording and execution on a device of the test's own; mapped buffers are read
        // and written within their sizes; every resource outlives the lists that name it.
        unsafe {
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).expect("D3D12CreateDevice");
            let device = device.expect("a D3D12 device");
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .expect("CreateCommandQueue");
            let run = |record: &mut dyn FnMut(&ID3D12GraphicsCommandList)| {
                let allocator: ID3D12CommandAllocator =
                    device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("CreateCommandAllocator");
                let list: ID3D12GraphicsCommandList = device
                    .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                    .expect("CreateCommandList");
                record(&list);
                list.Close().expect("Close");
                queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
                let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("CreateFence");
                let event = CreateEventW(None, false, false, None).expect("CreateEventW");
                queue.Signal(&fence, 1).expect("Signal");
                fence.SetEventOnCompletion(1, event).expect("SetEventOnCompletion");
                WaitForSingleObject(event, INFINITE);
                let _ = CloseHandle(event);
                assert!(device.GetDeviceRemovedReason().is_ok(), "the device was removed");
            };
            let buffer = |kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES| {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: u64::from(pitch * SMALL[1]),
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    ..Default::default()
                };
                let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
                let mut made: Option<ID3D12Resource> = None;
                device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made).expect("a buffer");
                made.unwrap()
            };
            let at_whole = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(resource),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let at_bytes = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(resource),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
            };
            // A plane as the title's copy is: of `bytes`, at rest.
            let plane = |bytes: &[u8]| {
                let desc = texture_desc(SMALL, FORMAT, D3D12_RESOURCE_FLAG_NONE);
                let texture = make_resource(&device, &desc, D3D12_RESOURCE_STATE_COPY_DEST, "a plane").unwrap();
                let upload = buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                let mut mapped = std::ptr::null_mut();
                upload.Map(0, None, Some(&mut mapped)).expect("Map");
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.cast::<u8>(), bytes.len());
                upload.Unmap(0, None);
                run(&mut |list| {
                    list.CopyTextureRegion(&at_whole(&texture), 0, 0, 0, &at_bytes(&upload), None);
                    list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, rest)]);
                });
                texture
            };
            let read = |texture: &ID3D12Resource| {
                let back = buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
                run(&mut |list| {
                    list.ResourceBarrier(&[transition(texture, rest, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    list.CopyTextureRegion(&at_bytes(&back), 0, 0, 0, &at_whole(texture), None);
                    list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, rest)]);
                });
                let mut mapped = std::ptr::null_mut();
                back.Map(0, None, Some(&mut mapped)).expect("Map");
                let bytes = std::slice::from_raw_parts(mapped.cast::<u8>(), (pitch * SMALL[1]) as usize).to_vec();
                back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
                bytes
            };
            // A plane's values at a place between its pixels' centres: the weighted mean of the four around it.
            let between = |bytes: &[u8], p: [f64; 2]| -> [f64; 4] {
                let (x, y) = (p[0].floor(), p[1].floor());
                let (fx, fy) = (p[0] - x, p[1] - y);
                let texel = |x: f64, y: f64, c: usize| {
                    let inside = x >= 0.0 && y >= 0.0 && x < f64::from(SMALL[0]) && y < f64::from(SMALL[1]);
                    if inside { f64::from(bytes[(y as usize * SMALL[0] as usize + x as usize) * 4 + c]) } else { 0.0 }
                };
                std::array::from_fn(|c| {
                    texel(x, y, c) * (1.0 - fx) * (1.0 - fy)
                        + texel(x + 1.0, y, c) * fx * (1.0 - fy)
                        + texel(x, y + 1.0, c) * (1.0 - fx) * fy
                        + texel(x + 1.0, y + 1.0, c) * fx * fy
                })
            };

            for scene in &scenes {
                let (what, at) = (scene.what, scene.at);
                let motion = camera(scene.pose, still);
                let from = earlier(&bring(&motion, SMALL), at, scene.w);
                let moved = [from[0] - at[0], from[1] - at[1]];
                assert!(moved[0].hypot(moved[1]) > 4.0, "{what}: the thing moves by {moved:?}");
                // The thing `back` of its way back to where the frame before had it.
                let drawn = |under: Layer, back: f64| {
                    plane_bytes(under, scene.thing, |p| [p[0] - at[0] - back * moved[0], p[1] - at[1] - back * moved[1]])
                };
                let now = drawn(scene.under, 0.0);
                let before = drawn(scene.under_before.unwrap_or(scene.under), 1.0);
                // What stays, and the thing as the later frame has it, each alone.
                let ground = plane_bytes(scene.under, &nothing, |p| p);
                let alone = plane_bytes(&nothing, scene.thing, |p| [p[0] - at[0], p[1] - at[1]]);
                let (earlier_plane, later_plane) = (plane(&before), plane(&now));
                let target = target_desc(&later_plane.GetDesc(), FORMAT).expect("a plane that is carried");
                let context = Context::make(&device, &later_plane, FORMAT).expect("a context");
                // Three pictures between the frames, each first holding nothing.
                let outputs: Vec<ID3D12Resource> =
                    (0..3).map(|_| make_resource(&device, &target, rest, "a carried plane").unwrap()).collect();
                let carry = |later: &ID3D12Resource, camera: Option<&Camera>, frame: u64| {
                    let motion = camera.map(|camera| (bring(camera, SMALL), camera.travel));
                    let mut done = None;
                    run(&mut |list| done = Some(context.record(&device, list, later, &outputs, rest, motion.as_ref(), frame)));
                    done.unwrap().expect("the passes are recorded")
                };
                // No frame before to go by.
                assert!(!carry(&earlier_plane, Some(&motion), 1));
                assert!(carry(&later_plane, Some(&motion), 2));
                for (k, output) in outputs.iter().enumerate() {
                    let time = (k + 1) as f64 / 4.0;
                    let carried = read(output);
                    let Some(most) = scene.carried else {
                        let other = carried.chunks_exact(4).zip(now.chunks_exact(4)).filter(|(a, b)| a != b).count();
                        assert!(carried == now, "{what}, picture {k}: {other} pixels are not the plane's");
                        continue;
                    };
                    // The thing belongs where it is at the picture's time, whole and once, as the later frame
                    // has it (a place between that frame's pixels has their weighted mean), over what stays; and
                    // where the thing is not by then, what stays shows as it is.
                    let back = [(1.0 - time) * moved[0], (1.0 - time) * moved[1]];
                    let (mut off, mut left, mut strays) = (0, 0, 0);
                    for (i, (carried, now)) in carried.chunks_exact(4).zip(now.chunks_exact(4)).enumerate() {
                        let (x, y) = (i % SMALL[0] as usize, i / SMALL[0] as usize);
                        let thing = between(&alone, [x as f64 - back[0], y as f64 - back[1]]);
                        let belongs: [f64; 4] =
                            std::array::from_fn(|c| thing[c] + f64::from(ground[i * 4 + c]) * (1.0 - thing[3] / 255.0));
                        let apart = |bytes: &[u8]| (0..4).map(|c| (f64::from(bytes[c]) - belongs[c]).abs()).fold(0.0, f64::max);
                        off += usize::from(apart(carried) > 40.0);
                        left += usize::from(apart(now) > 40.0);
                        strays += usize::from(thing[3] == 0.0 && apart(carried) > 20.0);
                    }
                    eprintln!(
                        "{what}, picture {} of 3: {off} pixels are not as the thing belongs (as the plane is: {left}); \
                         {strays} are not what stays where the thing is not",
                        k + 1
                    );
                    assert!(off <= most, "{what}, picture {k}: {off} pixels are not as the thing belongs");
                    assert!(off * 8 <= left, "{what}, picture {k}: {off} pixels off, {left} as the plane is");
                    assert!(strays <= most, "{what}, picture {k}: {strays} pixels are not what stays where the thing is not");
                }
                // A camera that did not move, and a frame that does not follow the one copied last.
                assert!(!carry(&later_plane, Some(&camera(scene.pose, scene.pose)), 3));
                assert!(!carry(&later_plane, Some(&motion), 5));
                assert!(!carry(&later_plane, None, 6));
            }
        }
    }
}
