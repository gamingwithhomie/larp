use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter1, IDXGIFactory1,
};

#[derive(Debug, Clone)]
pub struct GpuInfo {
    pub name: String,
    pub vram_mb: u64,
}

impl GpuInfo {
    pub fn detect() -> Option<Self> {
        // SAFETY: standard DXGI factory/adapter enumeration with no side effects.
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let mut best: Option<Self> = None;
            for idx in 0..8 {
                let Ok(adapter): Result<IDXGIAdapter1, _> = factory.EnumAdapters1(idx) else {
                    break;
                };
                let Ok(desc) = adapter.GetDesc1() else {
                    continue;
                };
                if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                    continue;
                }
                let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
                let name = String::from_utf16_lossy(&desc.Description[..end]).trim().to_owned();
                let vram_mb = (desc.DedicatedVideoMemory as u64) >> 20;
                if best.as_ref().is_none_or(|b| vram_mb > b.vram_mb) {
                    best = Some(Self { name, vram_mb });
                }
            }
            best
        }
    }

    pub fn summary_pill(&self) -> String {
        let gb = self.vram_mb as f64 / 1024.0;
        format!("{} · {:.1} GB VRAM", self.name, gb)
    }
}
