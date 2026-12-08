//! The GPU the host device is made on: `LARP_D3D12_ADAPTER`, else the first
//! high-performance adapter with enhanced barriers (#852), else DXGI's
//! default. One choice for the runtime's device (`larp-gpu` `host`) and the
//! translator's pipeline checks (`emit::host::choose_device`), so both land
//! on the same adapter.
//!
//! [`choose`] is a plain function of the adapters DXGI lists and of a probe
//! that makes a device on one (a D3D12 device with enhanced barriers), so it
//! is tested on made-up adapter lists, without a GPU.

/// The environment variable that names the adapter.
pub const VAR: &str = "LARP_D3D12_ADAPTER";

/// What `LARP_D3D12_ADAPTER` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<'a> {
    /// Unset or empty: the first high-performance adapter that makes a
    /// device, else DXGI's default.
    Auto,
    /// `default` (case ignored): DXGI's default adapter, which follows
    /// Windows' per-program graphics preference.
    Default,
    /// A number: the adapter at that DXGI index (`EnumAdapters1`). A number is
    /// always an index, never part of a name (`3050` is no RTX 3050).
    Index(u32),
    /// Anything else: the first adapter whose name holds it, case ignored.
    Name(&'a str),
}

impl<'a> Request<'a> {
    pub fn parse(value: &'a str) -> Self {
        let value = value.trim();
        if value.is_empty() {
            Self::Auto
        } else if value.eq_ignore_ascii_case("default") {
            Self::Default
        } else if let Ok(index) = value.parse() {
            Self::Index(index)
        } else {
            Self::Name(value)
        }
    }

    fn names<H>(&self, adapter: &Adapter<H>) -> bool {
        match *self {
            Self::Index(index) => adapter.index == index,
            Self::Name(name) => adapter.name.to_lowercase().contains(&name.to_lowercase()),
            Self::Auto | Self::Default => false,
        }
    }
}

/// An adapter as DXGI lists it, with `handle` the caller's own (the
/// `IDXGIAdapter1` to make the device on).
#[derive(Clone, Debug)]
pub struct Adapter<H> {
    /// Its place in `IDXGIFactory1::EnumAdapters1`, which
    /// `LARP_D3D12_ADAPTER` counts.
    pub index: u32,
    /// Its place in `EnumAdapterByGpuPreference(HIGH_PERFORMANCE)`; `None`
    /// where that lists it not (no `IDXGIFactory6`).
    pub rank: Option<u32>,
    /// `DXGI_ADAPTER_DESC1::AdapterLuid` ([`luid`]).
    pub luid: u64,
    /// The description, without its NUL padding.
    pub name: String,
    pub vendor: u32,
    pub vram_mb: u64,
    /// Microsoft's Basic Render Driver or WARP ([`is_software`]): never chosen.
    pub software: bool,
    pub handle: H,
}

/// Whether an adapter (`DXGI_ADAPTER_DESC1` `Flags`, `VendorId`, `DeviceId`)
/// is a software one: `DXGI_ADAPTER_FLAG_SOFTWARE`, or Microsoft's Basic
/// Render Driver, which some systems list without the flag.
pub fn is_software(flags: u32, vendor: u32, device: u32) -> bool {
    flags & 2 != 0 || (vendor == 0x1414 && device == 0x8c)
}

/// A `LUID` (`LowPart`, `HighPart`) as one number.
pub fn luid(low: u32, high: i32) -> u64 {
    (u64::from(high as u32) << 32) | u64::from(low)
}

/// What became of `LARP_D3D12_ADAPTER`, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Unset: the automatic choice.
    Auto,
    /// `default`.
    Default,
    /// The adapter it names made the device.
    Taken,
    /// It names no hardware adapter; the automatic choice was made.
    Unmatched,
    /// The adapter it names (DXGI index) made no device; the automatic
    /// choice was made without it.
    Refused { index: u32 },
}

/// The adapter chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick<D> {
    /// The device the probe made on the adapter with this LUID.
    Adapter { luid: u64, device: D },
    /// DXGI's default adapter: no device yet, the caller makes it.
    Default,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice<D> {
    pub pick: Pick<D>,
    pub asked: Asked,
}

/// The adapter `request` and the list choose. `make` makes the device on an
/// adapter, `None` where it cannot (no D3D12 device, or no enhanced
/// barriers); it is asked at most once per adapter, in the order of choice,
/// and never for a software adapter.
///
/// 1. `Default`: DXGI's default, nothing probed.
/// 2. `Index` / `Name`: the first hardware adapter by DXGI index it names. If
///    it makes no device, or nothing matches, the automatic choice follows (a
///    typo must not leave the run without a device), without that adapter.
/// 3. The hardware adapters in high-performance order: the first that makes
///    a device.
/// 4. Else DXGI's default.
pub fn choose<H, D>(request: Request<'_>, adapters: &[Adapter<H>], mut make: impl FnMut(&Adapter<H>) -> Option<D>) -> Choice<D> {
    let picked = |adapter: &Adapter<H>, device, asked| Choice { pick: Pick::Adapter { luid: adapter.luid, device }, asked };
    let mut refused = None;
    let asked = match request {
        Request::Default => return Choice { pick: Pick::Default, asked: Asked::Default },
        Request::Auto => Asked::Auto,
        Request::Index(_) | Request::Name(_) => {
            let named = adapters.iter().filter(|a| !a.software && request.names(a)).min_by_key(|a| a.index);
            match named {
                None => Asked::Unmatched,
                Some(adapter) => match make(adapter) {
                    Some(device) => return picked(adapter, device, Asked::Taken),
                    None => {
                        refused = Some(adapter.luid);
                        Asked::Refused { index: adapter.index }
                    }
                },
            }
        }
    };
    let mut ranked: Vec<&Adapter<H>> =
        adapters.iter().filter(|a| a.rank.is_some() && !a.software && Some(a.luid) != refused).collect();
    ranked.sort_by_key(|a| a.rank);
    for adapter in ranked {
        if let Some(device) = make(adapter) {
            return picked(adapter, device, asked);
        }
    }
    Choice { pick: Pick::Default, asked }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IGPU: u64 = 0x10;
    const DGPU: u64 = 0x20;
    const WARP: u64 = 0x30;

    /// A made-up adapter whose handle says whether it makes a device with
    /// enhanced barriers.
    fn adapter(index: u32, rank: Option<u32>, luid: u64, name: &str, enhanced_barriers: bool) -> Adapter<bool> {
        Adapter {
            index,
            rank,
            luid,
            name: name.to_owned(),
            vendor: 0,
            vram_mb: 0,
            software: false,
            handle: enhanced_barriers,
        }
    }

    /// A laptop: the iGPU at DXGI index 0 without enhanced barriers, the
    /// dGPU first by preference, the Basic Render Driver last.
    fn laptop() -> Vec<Adapter<bool>> {
        vec![
            adapter(0, Some(1), IGPU, "Intel(R) UHD Graphics", false),
            adapter(1, Some(0), DGPU, "NVIDIA GeForce RTX 3050 Laptop GPU", true),
            Adapter { software: true, ..adapter(2, Some(2), WARP, "Microsoft Basic Render Driver", true) },
        ]
    }

    /// `choose` with the probe the runtime and the translator share: the
    /// device is the LUID of an adapter with enhanced barriers. Also the
    /// LUIDs probed, in order.
    fn run(value: &str, adapters: &[Adapter<bool>]) -> (Choice<u64>, Vec<u64>) {
        let mut probed = Vec::new();
        let choice = choose(Request::parse(value), adapters, |a| {
            probed.push(a.luid);
            a.handle.then_some(a.luid)
        });
        (choice, probed)
    }

    fn on(luid: u64) -> Pick<u64> {
        Pick::Adapter { luid, device: luid }
    }

    #[test]
    fn values_parse_to_requests() {
        assert_eq!(Request::parse(""), Request::Auto);
        assert_eq!(Request::parse("  "), Request::Auto);
        assert_eq!(Request::parse("Default"), Request::Default);
        assert_eq!(Request::parse(" 1 "), Request::Index(1));
        assert_eq!(Request::parse("3050"), Request::Index(3050));
        assert_eq!(Request::parse("rtx 3050"), Request::Name("rtx 3050"));
    }

    #[test]
    fn unset_takes_the_first_high_performance_adapter_with_enhanced_barriers() {
        let (choice, probed) = run("", &laptop());
        assert_eq!(choice, Choice { pick: on(DGPU), asked: Asked::Auto });
        assert_eq!(probed, [DGPU]);
    }

    #[test]
    fn an_index_takes_that_adapter() {
        let desktop = [adapter(0, Some(0), DGPU, "AMD Radeon RX 9070 XT", true), adapter(1, Some(1), IGPU, "AMD Radeon(TM) Graphics", true)];
        assert_eq!(run("1", &desktop).0, Choice { pick: on(IGPU), asked: Asked::Taken });
        assert_eq!(run("0", &desktop).0, Choice { pick: on(DGPU), asked: Asked::Taken });
    }

    #[test]
    fn a_name_takes_the_first_adapter_by_index_that_holds_it() {
        assert_eq!(run("GeForce RTX 3050", &laptop()).0, Choice { pick: on(DGPU), asked: Asked::Taken });
        // Two cards of the same name: the lower DXGI index, whatever the
        // preference order.
        let twins = [adapter(1, Some(0), DGPU, "AMD Radeon RX 7600", true), adapter(0, Some(1), IGPU, "AMD Radeon RX 7600", true)];
        assert_eq!(run("radeon", &twins).0, Choice { pick: on(IGPU), asked: Asked::Taken });
    }

    #[test]
    fn default_probes_nothing_and_takes_dxgis_default() {
        let (choice, probed) = run("default", &laptop());
        assert_eq!(choice, Choice { pick: Pick::Default, asked: Asked::Default });
        assert!(probed.is_empty());
    }

    #[test]
    fn a_value_that_names_nothing_falls_back_to_the_automatic_choice() {
        assert_eq!(run("radeon", &laptop()).0, Choice { pick: on(DGPU), asked: Asked::Unmatched });
        // A number is an index: `3050` is no adapter here, not the RTX 3050 by name.
        assert_eq!(run("3050", &laptop()).0, Choice { pick: on(DGPU), asked: Asked::Unmatched });
    }

    #[test]
    fn a_software_adapter_is_never_chosen() {
        // Named by index or name, it matches nothing.
        assert_eq!(run("2", &laptop()).0, Choice { pick: on(DGPU), asked: Asked::Unmatched });
        assert_eq!(run("basic render", &laptop()).0, Choice { pick: on(DGPU), asked: Asked::Unmatched });
        // First by preference and able to make a device, it is passed over;
        // with no hardware adapter that makes one, DXGI's default is left.
        let only_warp = [
            Adapter { software: true, ..adapter(0, Some(0), WARP, "Microsoft Basic Render Driver", true) },
            adapter(1, Some(1), IGPU, "Intel(R) UHD Graphics", false),
        ];
        let (choice, probed) = run("", &only_warp);
        assert_eq!(choice, Choice { pick: Pick::Default, asked: Asked::Auto });
        assert_eq!(probed, [IGPU]);
    }

    #[test]
    fn an_adapter_without_enhanced_barriers_falls_through_to_the_next() {
        // Named: refused, and the automatic choice goes on without probing it again.
        let (choice, probed) = run("0", &laptop());
        assert_eq!(choice, Choice { pick: on(DGPU), asked: Asked::Refused { index: 0 } });
        assert_eq!(probed, [IGPU, DGPU]);
        let (choice, _) = run("intel", &laptop());
        assert_eq!(choice, Choice { pick: on(DGPU), asked: Asked::Refused { index: 0 } });
        // Unnamed: the first by preference lacks them, the second has them.
        let older_first = [
            adapter(0, Some(0), DGPU, "AMD Radeon RX 580", false),
            adapter(1, Some(1), IGPU, "AMD Radeon(TM) 780M", true),
        ];
        let (choice, probed) = run("", &older_first);
        assert_eq!(choice, Choice { pick: on(IGPU), asked: Asked::Auto });
        assert_eq!(probed, [DGPU, IGPU]);
        // None has them: DXGI's default (where the runtime then refuses a
        // device without them).
        let none = [adapter(0, Some(0), DGPU, "AMD Radeon RX 580", false)];
        assert_eq!(run("", &none).0, Choice { pick: Pick::Default, asked: Asked::Auto });
    }

    #[test]
    fn without_a_preference_order_only_a_named_adapter_is_probed() {
        // No `IDXGIFactory6`: no ranks, so no automatic choice, as before #852.
        let unranked = [adapter(0, None, IGPU, "Intel(R) UHD Graphics", true), adapter(1, None, DGPU, "NVIDIA GeForce RTX 3050", true)];
        assert_eq!(run("", &unranked).0, Choice { pick: Pick::Default, asked: Asked::Auto });
        assert_eq!(run("nvidia", &unranked).0, Choice { pick: on(DGPU), asked: Asked::Taken });
    }
}
