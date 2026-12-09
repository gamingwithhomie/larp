//! The rule by hash of the reflection ray budget's cull, read from its data files as
//! `emit::by_hash` reads them (`include!`). Here, not in `src/`, for the reason
//! `tiled_shadows.rs` gives: the data files are not among the translator's sources.

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    WaveWide,
    LanePairs,
    ConsoleBranches,
    WaveWideMade,
    LocalWaves,
}

const WHOLE: &[(u64, Rule)] = include!("../src/emit/by_hash/whole.rs");
const STRIPPED_GONE: &[u64] = include!("../src/emit/by_hash/stripped_gone.rs");

/// CS_RayBudgeting_Cull_RayBinning has a 32-lane form (#4658): it is in `STRIPPED_GONE` and
/// cannot run in lane pairs, so without a `WHOLE` entry its translation kept `WaveSize=64`,
/// which an NVIDIA host refuses, and the cull never ran.
#[test]
fn ray_budget_cull_is_wave_wide() {
    let hash = 0x03e3e26783a5799b_u64;
    let rule = WHOLE.iter().find(|e| e.0 == hash).map(|e| e.1);
    assert_eq!(rule, Some(Rule::WaveWide), "CS_RayBudgeting_Cull_RayBinning ({hash:016x})");
    assert!(STRIPPED_GONE.contains(&hash));
}
