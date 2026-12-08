//! The processor features this build is compiled for (`.cargo/config.toml`:
//! `target-cpu=x86-64-v2`), checked first thing in `main`, so that a
//! processor without them gets a message instead of an illegal-instruction
//! crash somewhere later.
//!
//! The check reads CPUID itself: `is_x86_feature_detected!` answers `true`
//! at compile time for the features the build targets, so it can't tell.
//! The failure path writes fixed strings through the standard library
//! (built for baseline SSE2), so it runs on any x86-64 processor.

use std::io::Write;

/// The bits of CPUID leaf 1's `ecx` x86-64-v2 needs, with their names.
const NEEDED: [(u32, &str); 6] = [
    (0, "SSE3"),
    (9, "SSSE3"),
    (13, "CMPXCHG16B"),
    (19, "SSE4.1"),
    (20, "SSE4.2"),
    (23, "POPCNT"),
];

/// Whether leaf 1's `ecx` lacks the feature at `bit`.
fn lacks(ecx: u32, bit: u32) -> bool {
    ecx & (1 << bit) == 0
}

/// Ends the process with a message when the processor lacks one of
/// [`NEEDED`].
#[inline(never)]
pub fn check() {
    let ecx = std::arch::x86_64::__cpuid(1).ecx;
    if NEEDED.iter().all(|&(bit, _)| !lacks(ecx, bit)) {
        return;
    }
    let mut err = std::io::stderr().lock();
    let _ = err.write_all(b"larp: this processor lacks");
    for &(bit, name) in &NEEDED {
        if lacks(ecx, bit) {
            let _ = err.write_all(b" ");
            let _ = err.write_all(name.as_bytes());
        }
    }
    let _ = err.write_all(
        b", which this build needs (x86-64-v2: SSE4.2 and POPCNT; \
          Intel Nehalem, AMD Bulldozer and later)\n",
    );
    let _ = err.flush();
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needed_bits_are_cpuid_leaf_1_ecx() {
        // SSE3 0, SSSE3 9, CMPXCHG16B 13, SSE4.1 19, SSE4.2 20, POPCNT 23.
        let mask = NEEDED.iter().fold(0u32, |m, &(bit, _)| m | 1 << bit);
        assert_eq!(mask, 0x0098_2201);
    }

    #[test]
    fn a_v2_processor_lacks_nothing() {
        // Nehalem's leaf 1 `ecx` (Core i7-920): no AVX, everything of v2.
        let nehalem = 0x0098_E3BD;
        assert!(NEEDED.iter().all(|&(bit, _)| !lacks(nehalem, bit)));
    }

    #[test]
    fn a_core_2_lacks_sse4_and_popcnt() {
        // Merom's leaf 1 `ecx` (Core 2 Duo E6600): SSE3, SSSE3, CMPXCHG16B.
        let merom = 0x0000_E3BD;
        let missing: Vec<_> = NEEDED
            .iter()
            .filter(|&&(bit, _)| lacks(merom, bit))
            .map(|&(_, n)| n)
            .collect();
        assert_eq!(missing, ["SSE4.1", "SSE4.2", "POPCNT"]);
    }

    #[test]
    fn this_processor_passes() {
        // The test binary itself is built for x86-64-v2 and is running.
        let ecx = std::arch::x86_64::__cpuid(1).ecx;
        assert!(NEEDED.iter().all(|&(bit, _)| !lacks(ecx, bit)));
    }
}
