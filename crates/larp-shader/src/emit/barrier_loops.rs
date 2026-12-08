//! Group barriers inside loops that the two host waves of a console wave leave at different
//! rounds (`LARP_SHADER_BARRIER_LOOPS=1`, VIctory 12-08; off by default, keyed).
//!
//! A console wave64 compute program on a host of 32-lane waves runs each console wave as two
//! host waves, each with its own control flow. A loop whose exit each lane decides for itself
//! goes round on the console while any of the wave's 64 lanes is left in it. On the host each
//! half goes round only while one of its own 32 lanes is left, so where the loop holds a group
//! barrier (the title's `s_barrier`, or a meeting the translation adds), a half whose lanes all
//! leave sooner runs fewer of them, and its next barriers meet the other waves' barriers of
//! earlier rounds (DropItLikeItsHot #92: the title's `CS_SortRayTiles` lost fog and cloud tiles).
//!
//! [`find`] is checked on every form whose host waves each carry half a console wave
//! (`super::emit_program`). Once it finds the fault, such forms of the program are refused and
//! the exact lane-pairs form is tried (`super::emit`: one host wave carries a whole console
//! wave and goes round as the console's does); a program it does not take keeps the form it
//! had before ([`unchecked`]).
//!
//! From RicerBoy/DropItLikeItsHot 07203181 (DILIH_BARRIER_LOOPS, GPL-3.0), whose rule is
//! Tidewalk's (`safe_single_wave_widen` in tidewalk-shader, GPL-3.0-or-later); [`find`] as
//! there, the routing rewritten for this tree's forms (no folded form here).

#![allow(dead_code)] // (Found's fields and Why::text: for the log line and tests)

use std::cell::Cell;

use crate::ir;
use crate::structure::{Atom, LaneExit, Structured};

/// Why a program has the fault's form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// A loop around a barrier that a lane leaves, or goes round again in, on its own.
    LaneExit,
    /// A loop around a barrier entered other than at its head.
    SecondWayIn,
}

impl Why {
    pub fn text(self) -> &'static str {
        match self {
            Why::LaneExit => "a barrier in a loop whose lanes leave at different rounds",
            Why::SecondWayIn => "a barrier in a loop with a second way in",
        }
    }
}

/// What [`find`] found: why, the barrier's block, the loop's head, and the block that decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub why: Why,
    pub barrier: usize,
    pub header: usize,
    pub at: usize,
}

/// The first loop around a group barrier in `p` that the halves of a console wave may leave
/// at different rounds ([`Why`]), if any. `met` are the IR blocks whose lowering made a group
/// barrier that waits (the title's `s_barrier` or one the translation adds); `st` is the lanes'
/// view of `p` that lowering used. A branch `st` has the whole wave take
/// ([`Structured::wide`]) is the wave's, as one on scalar values is; with `local` (each host
/// wave lowered as a wave of its own) a scalar a lane-mask operation sets is the half's.
pub fn find(p: &ir::Program, st: &Structured, met: &[usize], local: bool) -> Option<Found> {
    let n = p.blocks.len();
    let barriers: Vec<usize> = met.iter().copied().filter(|&b| b < n).collect();
    if barriers.is_empty() {
        return None;
    }
    let order = ir::reverse_postorder(&p.blocks);
    let mut rpo = vec![usize::MAX; n];
    for (i, &b) in order.iter().enumerate() {
        rpo[b] = i;
    }
    let succ = |b: usize| -> Vec<usize> {
        match p.blocks[b].exit {
            ir::Exit::Jump(t) => vec![t],
            ir::Exit::Branch { taken, not_taken } => vec![taken, not_taken],
            ir::Exit::End | ir::Exit::Indirect => Vec::new(),
        }
    };
    let mut pred = vec![Vec::new(); n];
    let mut back = Vec::new();
    for &b in &order {
        for t in succ(b) {
            pred[t].push(b);
            if rpo[t] <= rpo[b] {
                back.push((b, t));
            }
        }
    }
    // the wave's: a jump, or a branch on scalar values only that is not a test of a lane mask
    let the_waves = |b: usize| match st.exits.get(b) {
        Some(LaneExit::Jump(_)) => true,
        Some(&LaneExit::Branch { when, .. }) => {
            st.wide.contains(&b)
                || st.wave_any.get(b).copied().flatten().is_none()
                    && st.bools.support(when).iter().all(|a| match a {
                        Atom::Uniform(v) => !(local && st.scc_some.contains_key(v)),
                        _ => false,
                    })
        }
        _ => false,
    };
    let mut inside = vec![false; n];
    for &(latch, header) in &back {
        // the natural loop: the head and what reaches the latch without passing it
        inside.fill(false);
        inside[header] = true;
        let mut stack = Vec::new();
        if !inside[latch] {
            inside[latch] = true;
            stack.push(latch);
        }
        while let Some(v) = stack.pop() {
            for &u in &pred[v] {
                if !inside[u] {
                    inside[u] = true;
                    stack.push(u);
                }
            }
        }
        let Some(&barrier) = barriers.iter().find(|&&b| inside[b]) else { continue };
        let found = |why, at| Some(Found { why, barrier, header, at });
        // The walk takes every predecessor, so it reaches the entry only along a path that goes
        // round the head: a second way in (the head does not dominate the latch).
        if inside[order[0]] && header != order[0] {
            return found(Why::SecondWayIn, latch);
        }
        for u in (0..n).filter(|&u| inside[u] && rpo[u] != usize::MAX) {
            let leaves_or_turns = succ(u).into_iter().any(|t| !inside[t] || rpo[t] <= rpo[u]);
            if leaves_or_turns && !the_waves(u) {
                return found(Why::LaneExit, u);
            }
        }
    }
    None
}

thread_local! {
    /// What the check of a form found in the program being translated on this thread.
    static FOUND: Cell<Option<Found>> = const { Cell::new(None) };
    /// The check is skipped ([`unchecked`]).
    static SKIP: Cell<bool> = const { Cell::new(false) };
    /// The exact lane-pairs form is being tried for a program the check found ([`exact`]).
    static EXACT: Cell<bool> = const { Cell::new(false) };
}

/// The refusal of a form [`check`] finds the fault in.
pub(super) const REFUSED: &str = "a group barrier in a loop the halves of a console wave may leave at different rounds";

/// Whether programs of the fault's form are routed (`LARP_SHADER_BARRIER_LOOPS=1`).
pub(super) fn on() -> bool {
    crate::barrier_loops()
}

/// Starts the translation of a program: nothing found yet. Gives what an outer translation on
/// this thread had found, for [`end`].
pub(super) fn begin() -> Scope {
    Scope(FOUND.replace(None))
}

/// What [`begin`] started: the outer translation's finding, put back when dropped, on unwind too
/// (a compile worker catches a translation's panic and goes on with the next program).
pub(super) struct Scope(Option<Found>);

impl Drop for Scope {
    fn drop(&mut self) {
        FOUND.set(self.0);
    }
}

/// Puts a thread-local flag back when dropped, on unwind too.
struct Restore(&'static std::thread::LocalKey<Cell<bool>>, bool);

impl Drop for Restore {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}

/// What the checks found since [`begin`].
pub(super) fn found() -> Option<Found> {
    FOUND.get()
}

/// Runs `f` with the check off (a program the exact form does not take keeps its old form).
pub(super) fn unchecked<R>(f: impl FnOnce() -> R) -> R {
    let _restore = Restore(&SKIP, SKIP.replace(true));
    f()
}

/// Runs `f` as the exact form's try for a program the check found: the lane-pairs form then
/// takes programs with group memory ([`exact_now`]).
pub(super) fn exact<R>(f: impl FnOnce() -> R) -> R {
    let _restore = Restore(&EXACT, EXACT.replace(true));
    f()
}

/// Whether [`exact`] runs on this thread.
pub(super) fn exact_now() -> bool {
    EXACT.get()
}

/// Whether the check applies to a form lowered with `split` (a console wave64 compute program
/// on a 32-lane host, in a form whose host waves each carry half a console wave).
pub(super) fn applies(split: bool) -> bool {
    split && !SKIP.get() && on()
}

/// The check of a form that lowered (`met`, `local` as [`find`] takes them): `Err` when the
/// fault is found in it, or was found in another form of the program since [`begin`].
pub(super) fn check(p: &ir::Program, st: &Structured, met: &[usize], local: bool) -> Result<(), Found> {
    if let Some(found) = FOUND.get() {
        return Err(found);
    }
    match find(p, st, met, local) {
        Some(found) => {
            FOUND.set(Some(found));
            Err(found)
        }
        None => Ok(()),
    }
}

#[cfg(test)]
mod unwind_tests {
    use super::{EXACT, FOUND, Found, SKIP, Why, begin, exact, exact_now, unchecked};

    const SOME: Found = Found { why: Why::LaneExit, barrier: 1, header: 0, at: 2 };

    /// A translation that panics inside [`unchecked`] or [`exact`] leaves the flags as they were
    /// for the next program the worker translates; so does one that panics inside [`begin`]'s scope.
    #[test]
    fn flags_and_scope_are_restored_on_unwind() {
        assert!(std::panic::catch_unwind(|| unchecked(|| panic!("translation"))).is_err());
        assert!(!SKIP.get());
        assert!(std::panic::catch_unwind(|| exact(|| panic!("translation"))).is_err());
        assert!(!EXACT.get());
        assert!(!exact_now());
        FOUND.set(Some(SOME));
        assert!(
            std::panic::catch_unwind(|| {
                let _scope = begin();
                FOUND.set(None);
                panic!("translation")
            })
            .is_err()
        );
        assert_eq!(FOUND.get(), Some(SOME));
        FOUND.set(None);
    }
}

#[cfg(test)]
mod find_tests {
    use super::{Why, find};
    use crate::{ir, structure};

    const S_BARRIER: u32 = 0xbf8a_0000;
    const S_ENDPGM: u32 = 0xbf81_0000;
    const S_BRANCH: u32 = 0xbf82_0000;
    const S_CBRANCH_SCC1: u32 = 0xbf85_0000;
    const S_CBRANCH_VCCNZ: u32 = 0xbf87_0000;
    const V_CMP_LT_U32_V0_V1: u32 = 0x7d82_0300;
    const S_ADD_S0_1: u32 = 0x8000_8100; // s_add_u32 s0, s0, 1
    const S_CMP_LT_S0_8: u32 = 0xbf0a_8800; // s_cmp_lt_u32 s0, 8
    const S_CMP_EQ_S1_0: u32 = 0xbf06_8001; // s_cmp_eq_u32 s1, 0

    fn build(words: &[u32]) -> (ir::Program, structure::Structured) {
        let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let program = ir::build(&code, true, 4).expect("decodes");
        let st = structure::structure(&program).expect("structures");
        (program, st)
    }

    /// The jump offset in words from the instruction after the branch.
    fn to(op: u32, offset: i16) -> u32 {
        op | u32::from(offset as u16)
    }

    #[test]
    fn a_barrier_in_a_loop_the_lanes_decide_is_found() {
        // (the first instruction only keeps the loop's head off the program's entry)
        let (p, st) = build(&[S_ADD_S0_1, S_BARRIER, V_CMP_LT_U32_V0_V1, to(S_CBRANCH_VCCNZ, -3), S_ENDPGM]);
        let found = find(&p, &st, &[1], false).expect("found");
        assert_eq!((found.why, found.header, found.barrier), (Why::LaneExit, 1, 1));
        // no meeting inside the loop: nothing to find
        assert_eq!(find(&p, &st, &[], false), None);
    }

    #[test]
    fn a_loop_on_scalar_values_is_the_waves() {
        let (p, st) = build(&[S_ADD_S0_1, S_BARRIER, S_ADD_S0_1, S_CMP_LT_S0_8, to(S_CBRANCH_SCC1, -4), S_ENDPGM]);
        assert_eq!(find(&p, &st, &[1], false), None);
    }

    #[test]
    fn a_second_way_into_the_loop_is_found() {
        let (mut p, st) = build(&[
            S_CMP_EQ_S1_0,
            to(S_CBRANCH_SCC1, 5), // 0: before the loop, or past it
            S_BARRIER,
            to(S_BRANCH, 0), // 1: the head
            S_ADD_S0_1,
            S_CMP_LT_S0_8,
            to(S_CBRANCH_SCC1, -5), // 2: the latch, back to the head
            S_ENDPGM,               // 3
        ]);
        assert_eq!(p.blocks.len(), 4);
        assert_eq!(find(&p, &st, &[1], false), None);
        // `ir::build` splits such loops, so the second entry is added by hand
        p.blocks[0].exit = ir::Exit::Branch { taken: 1, not_taken: 2 };
        let found = find(&p, &st, &[1], false).expect("found");
        assert_eq!((found.why, found.header), (Why::SecondWayIn, 1));
    }
}
