//! `ir::build` on scalar register codes past the machine's (128 and up).
//!
//! An 8-bit VALU field that names a scalar destination (`v_readlane_b32`,
//! `v_readfirstlane_b32`, a VOP3 compare) can encode codes 128-255, which
//! are not registers; the IR uses those codes for scalars the compiler
//! parked in VGPR lanes. A program that encodes one is refused, and the
//! parked codes still work.

use larp_shader::ShaderError;
use larp_shader::gfx10;
use larp_shader::ir::{self, PARKED, Reg};

const S_ENDPGM: u32 = 0xBF81_0000;
/// VOP3 operand codes: inline constant 0 (1-64 follow it), v0, v1, v2.
const ZERO: u32 = 128;
const V0: u32 = 256;
const V1: u32 = 257;
const V2: u32 = 258;

fn vop3(opcode: u32, vdst: u32, src0: u32, src1: u32) -> [u32; 2] {
    [0xD400_0000 | opcode << 16 | vdst, src1 << 9 | src0]
}

/// `v_readlane_b32 s<vdst>, v<src0 - 256>, 0`.
fn readlane(vdst: u32, src0: u32) -> [u32; 2] {
    readlane_at(vdst, src0, 0)
}

/// `v_readlane_b32 s<vdst>, v<src0 - 256>, <lane>`.
fn readlane_at(vdst: u32, src0: u32, lane: u32) -> [u32; 2] {
    vop3(0x360, vdst, src0, ZERO + lane)
}

/// `v_writelane_b32 v<vdst>, s<src0>, 0`.
fn writelane(vdst: u32, src0: u32) -> [u32; 2] {
    writelane_at(vdst, src0, 0)
}

/// `v_writelane_b32 v<vdst>, s<src0>, <lane>`.
fn writelane_at(vdst: u32, src0: u32, lane: u32) -> [u32; 2] {
    vop3(0x361, vdst, src0, ZERO + lane)
}

/// VOP3 `v_cmp_eq_u32 s[<vdst>:...], v0, v2`.
fn cmp_eq(vdst: u32) -> [u32; 2] {
    vop3(0x0C2, vdst, V0, V2)
}

/// VOP1 `v_readfirstlane_b32 s<vdst>, v0`.
fn readfirstlane(vdst: u32) -> u32 {
    0x7E00_0000 | vdst << 17 | 0x02 << 9 | V0
}

/// `s_load_dword<x n> s[sdata:...], s[0:1], 0` (SMEM, `soffset` null).
fn s_load(opcode: u32, sdata: u32) -> [u32; 2] {
    [0xF400_0000 | opcode << 18 | sdata << 6, 125 << 25]
}

/// `words` then `s_endpgm`, checked to decode as `listing`, through `ir::build`.
fn build(words: &[u32], listing: &[&str], wave64: bool) -> Result<ir::Program, ShaderError> {
    let code: Vec<u8> = words
        .iter()
        .chain(&[S_ENDPGM])
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let text: Vec<String> = gfx10::decode(&code)
        .unwrap()
        .iter()
        .map(|i| i.text(wave64))
        .collect();
    let mut want: Vec<&str> = listing.to_vec();
    want.push("s_endpgm");
    assert_eq!(text, want);
    ir::build(&code, wave64, 8)
}

fn refused(result: Result<ir::Program, ShaderError>) {
    match result {
        Err(ShaderError::Isa { offset: 0, reason }) => {
            assert_eq!(reason, "register range out of bounds");
        }
        other => panic!("expected the first instruction refused, got {other:?}"),
    }
}

/// Every scalar register the built program reads or writes.
fn scalars(p: &ir::Program) -> Vec<u8> {
    let mut codes: Vec<u8> = p
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .flat_map(|i| i.reads.iter().chain(&i.writes))
        .filter_map(|r| match r.0 {
            Reg::S(c) => Some(c),
            _ => None,
        })
        .collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

#[test]
fn readlane_into_a_code_past_the_machines_is_refused() {
    refused(build(
        &readlane(200, V0),
        &["v_readlane_b32 exec_hi, v0, 0"],
        true,
    ));
}

#[test]
fn compare_into_codes_past_the_machines_is_refused_beside_a_parked_lane() {
    // The lane move makes the IR look for parked scalars before it reads the
    // compare.
    let words = [cmp_eq(254), writelane(1, 0)].concat();
    let listing = ["v_cmp_eq_u32 exec_hi, v0, v2", "v_writelane_b32 v1, s0, 0"];
    refused(build(&words, &listing, true));
}

#[test]
fn compare_into_codes_past_the_machines_is_refused_alone() {
    refused(build(&cmp_eq(200), &["v_cmp_eq_u32 exec_hi, v0, v2"], true));
}

#[test]
fn readfirstlane_into_a_code_past_the_machines_is_refused() {
    refused(build(
        &[readfirstlane(200)],
        &["v_readfirstlane_b32 exec_hi, v0"],
        true,
    ));
}

#[test]
fn the_last_machine_code_is_kept_and_the_next_refused_by_readlane() {
    let p = build(&readlane(127, V0), &["v_readlane_b32 exec_hi, v0, 0"], true).unwrap();
    assert!(scalars(&p).contains(&127));
    refused(build(
        &readlane(128, V0),
        &["v_readlane_b32 exec_hi, v0, 0"],
        true,
    ));
}

#[test]
fn the_last_machine_code_is_kept_and_the_next_refused_by_readfirstlane() {
    let p = build(
        &[readfirstlane(127)],
        &["v_readfirstlane_b32 exec_hi, v0"],
        false,
    )
    .unwrap();
    assert!(scalars(&p).contains(&127));
    refused(build(
        &[readfirstlane(128)],
        &["v_readfirstlane_b32 exec_hi, v0"],
        false,
    ));
}

#[test]
fn the_last_machine_codes_are_kept_and_the_next_refused_by_a_compare() {
    // A wave32 mask is one code; a wave64 one two, ending at 127.
    let p = build(&cmp_eq(127), &["v_cmp_eq_u32 exec_hi, v0, v2"], false).unwrap();
    assert!(scalars(&p).contains(&127));
    refused(build(
        &cmp_eq(128),
        &["v_cmp_eq_u32 exec_hi, v0, v2"],
        false,
    ));
    let p = build(&cmp_eq(126), &["v_cmp_eq_u32 exec, v0, v2"], true).unwrap();
    assert!(scalars(&p).contains(&127));
    refused(build(&cmp_eq(127), &["v_cmp_eq_u32 exec_hi, v0, v2"], true));
}

/// Loads that name every SGPR, VCC and trap temporary, so that scalars
/// parked after them get the codes from `PARKED` up; with their listing.
fn every_machine_code() -> (Vec<u32>, Vec<String>) {
    let mut words = Vec::new();
    let mut listing = Vec::new();
    for sdata in (0..112).step_by(16) {
        words.extend(s_load(4, sdata));
        listing.push(format!(
            "s_load_dwordx16 s[{sdata}:{}], s[0:1], null",
            sdata + 15
        ));
    }
    words.extend(s_load(3, 112));
    words.extend(s_load(2, 120));
    listing.push("s_load_dwordx8 ttmp[4:11], s[0:1], null".into());
    listing.push("s_load_dwordx4 ttmp[12:15], s[0:1], null".into());
    (words, listing)
}

fn build_listed(words: &[u32], listing: &[String], wave64: bool) -> ir::Program {
    let listing: Vec<&str> = listing.iter().map(String::as_str).collect();
    build(words, &listing, wave64).unwrap()
}

#[test]
fn a_scalar_parked_past_the_machines_codes_is_kept() {
    let (mut words, mut listing) = every_machine_code();
    words.extend(writelane(1, 0));
    words.extend(readlane(0, V1));
    listing.push("v_writelane_b32 v1, s0, 0".into());
    listing.push("v_readlane_b32 s0, v1, 0".into());
    let p = build_listed(&words, &listing, false);
    assert_eq!(scalars(&p)[scalars(&p).len() - 1], PARKED);
}

#[test]
fn a_scalar_pair_parked_past_the_machines_codes_is_kept() {
    // Two neighbouring lanes saved and restored together are one wave64
    // pair, moved by one instruction into two codes.
    let (mut words, mut listing) = every_machine_code();
    words.extend(writelane_at(1, 0, 0));
    words.extend(writelane_at(1, 1, 1));
    words.extend(readlane_at(0, V1, 0));
    words.extend(readlane_at(1, V1, 1));
    listing.push("v_writelane_b32 v1, s0, 0".into());
    listing.push("v_writelane_b32 v1, s1, 1".into());
    listing.push("v_readlane_b32 s0, v1, 0".into());
    listing.push("v_readlane_b32 s1, v1, 1".into());
    let p = build_listed(&words, &listing, true);
    let pair = [Reg::S(PARKED), Reg::S(PARKED + 1)];
    let moves = p
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter(|i| {
            let regs: Vec<Reg> = i.writes.iter().chain(&i.reads).map(|r| r.0).collect();
            pair.iter().all(|r| regs.contains(r))
        })
        .count();
    assert_eq!(moves, 2, "the save and the restore each move the pair");
}

#[test]
fn scalars_parked_up_to_the_last_code_are_kept() {
    // 64 lanes of v1 and 63 of v2 take every code from `PARKED` to 254.
    let (mut words, mut listing) = every_machine_code();
    let slots: Vec<(u32, u32)> = (0..64)
        .map(|lane| (1, lane))
        .chain((0..63).map(|lane| (2, lane)))
        .collect();
    for &(v, lane) in &slots {
        words.extend(writelane_at(v, 0, lane));
        listing.push(format!("v_writelane_b32 v{v}, s0, {lane}"));
    }
    for &(v, lane) in &slots {
        words.extend(readlane_at(0, 256 + v, lane));
        listing.push(format!("v_readlane_b32 s0, v{v}, {lane}"));
    }
    let p = build_listed(&words, &listing, false);
    let parked: Vec<u8> = scalars(&p).into_iter().filter(|&c| c >= PARKED).collect();
    assert_eq!(parked, (PARKED..=254).collect::<Vec<u8>>());
}
