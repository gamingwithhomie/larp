use larp_game::settings::{Page, SETTINGS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    OptionsIni,
    SettingsIni,
    CliFlags,
    EnvVars,
}

#[derive(Debug, Clone)]
pub enum ValueSpec {
    Bool,
    Choice(&'static [&'static str]),
    Text,
}

#[derive(Debug, Clone)]
pub struct CatalogItem {
    pub id: String,
    pub category: Category,
    pub section: Option<&'static str>,
    pub description: String,
    pub default_val: String,
    pub spec: ValueSpec,
}

pub fn build_catalog() -> Vec<CatalogItem> {
    let mut items = Vec::new();

    // 1. options.ini
    items.push(CatalogItem {
        id: "frame_rate".into(),
        category: Category::OptionsIni,
        section: None,
        description: "Package launcher frame-rate cap (30, 40, or 60 fps).".into(),
        default_val: "60".into(),
        spec: ValueSpec::Choice(&["30", "40", "60"]),
    });
    items.push(CatalogItem {
        id: "stream_budget".into(),
        category: Category::OptionsIni,
        section: None,
        description: "Streamed texture & geometry budget in MB ('default' or e.g. '2500').".into(),
        default_val: "default".into(),
        spec: ValueSpec::Text,
    });

    // 2. All 83 settings.ini keys from larp-game
    for s in SETTINGS {
        let section = match s.page {
            Page::Picture => Some("picture"),
            Page::Untested => Some("untested"),
        };
        let mut choices: Vec<&'static str> = vec!["default"];
        choices.extend(s.choices.iter().map(|c| c.text));
        let leaked: &'static [&'static str] = Box::leak(choices.into_boxed_slice());
        items.push(CatalogItem {
            id: s.key.to_owned(),
            category: Category::SettingsIni,
            section,
            description: format!("{}: {}", s.label, s.about),
            default_val: "default".into(),
            spec: ValueSpec::Choice(leaked),
        });
    }

    // 3. CLI Flags
    for (id, desc, def, spec) in [
        ("--console", "Target console profile passed to larp.exe (series-s or series-x).", "series-s", ValueSpec::Choice(&["series-x", "series-s"])),
        ("--stream-budget", "Override streamed memory budget in MB.", "", ValueSpec::Text),
        ("--card-budget", "Override GPU VRAM budget in MB.", "", ValueSpec::Text),
        ("--unimplemented", "Behavior when title calls an unimplemented import (trap or zero).", "trap", ValueSpec::Choice(&["trap", "zero"])),
        ("--strict", "Disable host DLL pass-through (require HLE for all imports).", "false", ValueSpec::Bool),
        ("-skipToIIS", "Skip intro video and boot straight to main screen.", "true", ValueSpec::Bool),
    ] {
        items.push(CatalogItem {
            id: id.into(),
            category: Category::CliFlags,
            section: None,
            description: desc.into(),
            default_val: def.into(),
            spec,
        });
    }

    // 4. Environment Variables (all audited LARP_* & VKD3D_CONFIG vars)
    let envs: &[(&str, &str, &str, ValueSpec)] = &[
        ("LARP_RESOLUTION", "Force output resolution at startup (e.g. 1920x1080).", "1920x1080", ValueSpec::Text),
        ("LARP_FRAME_RATE", "Override frame-rate cap (30, 40, 60).", "60", ValueSpec::Choice(&["30", "40", "60"])),
        ("LARP_UPSCALER", "Force upscaler backend (off, dlss, fsr).", "dlss", ValueSpec::Choice(&["off", "dlss", "fsr"])),
        ("LARP_UPSCALER_SCALE", "Force upscaler render scale (0.33 to 1.0).", "0.5", ValueSpec::Text),
        ("LARP_SHARPENING", "Force upscaler sharpening (off or 0.0 to 1.0).", "0.6", ValueSpec::Text),
        ("LARP_FRAME_GENERATION", "Force frame generation multiplier (off, 2x, 3x, 4x).", "off", ValueSpec::Choice(&["off", "2x", "3x", "4x"])),
        ("LARP_FRAME_GENERATOR", "Force frame generator backend (dlss, fsr, mvfg, ditto).", "fsr", ValueSpec::Choice(&["dlss", "fsr", "mvfg", "ditto"])),
        ("LARP_FG_HUDLESS", "Enable HUD-less frame generation capture (1 = on, 0 = off).", "1", ValueSpec::Bool),
        ("LARP_FG_PACE_MADE", "Pace frame generation on first generated frame (1 = on, 0 = off).", "1", ValueSpec::Bool),
        ("LARP_REFLEX", "Force NVIDIA Reflex mode (off, on, boost).", "on", ValueSpec::Choice(&["off", "on", "boost"])),
        ("LARP_REFLEX_SLEEP", "Enable NVIDIA Reflex pre-tick CPU sleep (1 = on, 0 = off).", "1", ValueSpec::Bool),
        ("LARP_TEXTURE_DETAIL", "Force texture mip detail (full, 1 level down, 2 levels down).", "full", ValueSpec::Choice(&["full", "1 level down", "2 levels down"])),
        ("LARP_DISPLAY_MODE", "Startup display mode (windowed, borderless, fullscreen).", "windowed", ValueSpec::Choice(&["windowed", "borderless", "fullscreen"])),
        ("LARP_MOUSE_CAMERA", "Mouse camera mode (direct = 1:1 raw look, stick = emulated right stick).", "direct", ValueSpec::Choice(&["direct", "stick"])),
        ("LARP_KEEP_DRAWN_PIPELINES", "Keep previously drawn graphics pipelines resident (1 = on, 0 = off).", "1", ValueSpec::Bool),
        ("LARP_CVV", "Enable NVAPI CPU-visible VRAM (1 = on, 0 = off).", "0", ValueSpec::Bool),
        ("LARP_HDR", "Enable HDR10 swapchain output when Windows HDR is active (1 = on, 0 = off).", "0", ValueSpec::Bool),
        ("LARP_KEPT_MIPS_MB", "Max retained idle streamed mips in MiB (upstream v1.2.3 cap).", "512", ValueSpec::Text),
        ("LARP_NO_RT", "Disable hardware DXR 1.1 ray tracing / BVH builder hooks (1 = off).", "0", ValueSpec::Bool),
        ("LARP_PERF_OVERLAY", "Show F9 performance overlay at startup (1 = on, 0 = off).", "0", ValueSpec::Bool),
        ("LARP_RT_POSITIONS_MB", "DXR hit-triangle positions pool size in MiB (1..4095).", "512", ValueSpec::Text),
        ("LARP_RT_WHOLE", "Keep whole RT position pool resident.", "1", ValueSpec::Bool),
        ("LARP_ALIAS_SHARE", "Share alias pool memory across heaps (1 = on, 0 = off).", "1", ValueSpec::Bool),
        ("LARP_ONE_QUEUE", "Serialize all GPU work onto one host graphics queue (1 = on).", "1", ValueSpec::Bool),
        ("LARP_SUBRENDER_WORKERS", "Title parallel recording threads (5..8; 8 is default).", "8", ValueSpec::Choice(&["5", "6", "7", "8"])),
        ("LARP_CORES", "Thread placement mode (fast, title, free).", "fast", ValueSpec::Choice(&["fast", "title", "free"])),
        ("LARP_VIEW_LIMIT", "Override shader-visible descriptor heap view limit.", "1000000", ValueSpec::Text),
        ("LARP_DLSS_PRESET", "DLSS preset letter (A..O; default M).", "M", ValueSpec::Text),
        ("LARP_DLSS_PATH", "Folder containing nvngx_dlss.dll / nvngx_dlssg.dll.", "", ValueSpec::Text),
        ("LARP_DLSS_LOG", "Enable NGX / DLSS verbose logging (1 = on).", "1", ValueSpec::Bool),
        ("LARP_DLSS_JITTER", "DLSS jitter polarity ('negate' or unset).", "negate", ValueSpec::Text),
        ("LARP_FSR_PATH", "Folder containing amd_fidelityfx_loader_dx12.dll.", "", ValueSpec::Text),
        ("LARP_SHADER_REPLACE", "Folder containing compiled .dxil shader replacements.", "", ValueSpec::Text),
        ("LARP_SHADER_SAVE", "Dump translated console/DXIL shaders to folder.", "", ValueSpec::Text),
        ("LARP_SKIP_PIPELINES", "Comma-separated pipeline hashes to skip.", "", ValueSpec::Text),
        ("LARP_SHADER_OPT", "Shader optimizer bitmask (decimal or 0x hex).", "", ValueSpec::Text),
        ("LARP_MESH_EDGE_FLAGS", "Emit mesh shader edge flags (1 = on).", "1", ValueSpec::Bool),
        ("LARP_HOST_MAX_WAVE", "Force translator target wave size (32 or 64).", "32", ValueSpec::Choice(&["32", "64"])),
        ("LARP_DXIL", "Explicit path to dxil.dll.", "", ValueSpec::Text),
        ("LARP_SDL_PATH", "Folder containing SDL3.dll.", "", ValueSpec::Text),
        ("LARP_CACHE_DIR", "Override shader/pipeline/dstorage cache directory.", "", ValueSpec::Text),
        ("LARP_DATA_DIR", "Override saves/settings.ini data directory.", "", ValueSpec::Text),
        ("LARP_GAME_DIR", "Override GTA VI game directory.", "", ValueSpec::Text),
        ("LARP_LOG", "Tracing log filter (e.g. info, debug, larp_gpu=debug).", "info", ValueSpec::Text),
        ("LARP_FRAME_PROFILE", "Log per-frame CPU + submit-phase telemetry breakdown (1 = on, 0 = off).", "1", ValueSpec::Bool),
        ("LARP_FRAME_PROFILE_RECORD", "Time every command-list record call in frame profile (1 = on, 0 = off).", "0", ValueSpec::Bool),
        ("LARP_CAPTURE", "Folder path to save built-in frame captures (e.g. G:\\Big Larp\\captures).", "", ValueSpec::Text),
        ("LARP_CAPTURE_FRAMES", "Number of frames to capture when LARP_CAPTURE is set (default 1).", "1", ValueSpec::Text),
        ("LARP_STALL_S", "GPU stall watchdog timeout in seconds (default 20).", "20", ValueSpec::Text),
        ("LARP_MIPS_CAP_MB", "Max retained idle streamed mips in MiB (default 1024; 0 = budget-only).", "1024", ValueSpec::Text),
        ("LARP_DSTORAGE_CACHE_GB", "DirectStorage disk cache cap in GB.", "256", ValueSpec::Text),
        ("LARP_DSTORAGE_CACHE_CHECK", "Verify DirectStorage cache integrity (1 = on).", "1", ValueSpec::Bool),
        ("LARP_D3D12_DEBUG", "Enable D3D12 debug layer (1 = on).", "1", ValueSpec::Bool),
        ("LARP_D3D12_GBV", "Enable D3D12 GPU-Based Validation (requires LARP_D3D12_DEBUG).", "1", ValueSpec::Bool),
        ("LARP_D3D12_DRED", "Enable D3D12 DRED breadcrumbs (1 = on).", "1", ValueSpec::Bool),
        ("LARP_GPU_TIMING", "Enable per-pass GPU timing queries.", "1", ValueSpec::Bool),
        ("LARP_NAME_OBJECTS", "Name D3D12 resources for debugging.", "1", ValueSpec::Bool),
        ("LARP_NOTE_BUFFERS", "Annotate buffer lifetimes in logs (1 = on).", "1", ValueSpec::Bool),
        ("LARP_ASK_WHY", "Enable askwhy memory diagnostics (1 = on).", "1", ValueSpec::Bool),
        ("LARP_HEAP_CHECK", "Verify fed graphics heap integrity (diagnostics).", "1", ValueSpec::Bool),
        ("LARP_KEPT_CHECK", "Verify kept mip textures (1 = on).", "1", ValueSpec::Bool),
        ("LARP_WRITERS", "Log buffer writers (1 = on).", "1", ValueSpec::Bool),
        ("LARP_PIX", "Auto-load WinPixGpuCapturer.dll from Program Files.", "1", ValueSpec::Bool),
        ("LARP_WARP", "Run on Microsoft WARP software adapter (1 = on).", "1", ValueSpec::Bool),
        ("VKD3D_CONFIG", "vkd3d-proton config flags (e.g. fault).", "", ValueSpec::Text),
    ];

    for &(id, desc, def, ref spec) in envs {
        items.push(CatalogItem {
            id: id.into(),
            category: Category::EnvVars,
            section: None,
            description: desc.into(),
            default_val: def.into(),
            spec: spec.clone(),
        });
    }

    items
}
