// SPDX-License-Identifier: GPL-3.0-or-later

#[test]
#[ignore = "manual throughput measurement"]
fn parallel_plain_timing() {
    use std::{hint::black_box, time::Instant};
    let t = &Tables::parse(&tables()).unwrap();
    for bc in [1, 3, 4, 5] {
        let (widths, per) = layout(bc);
        let records = random_records(widths, per, 4096, false);
        let src = &stream(widths, per, &records);
        for workers in [1, 8] {
            let mut times = Vec::new();
            for _ in 0..7 {
                let start = Instant::now();
                std::thread::scope(|scope| {
                    for _ in 0..workers {
                        scope.spawn(move || {
                            let mut dst = vec![0; 4096 * if matches!(bc, 1 | 4) { 8 } else { 16 }];
                            for _ in 0..128 {
                                decode(bc, black_box(src), black_box(&mut dst), t).unwrap();
                                black_box(&dst);
                            }
                        });
                    }
                });
                times.push(start.elapsed().as_micros());
            }
            times.sort_unstable();
            eprintln!("BC{bc} workers={workers} median_us={} samples={times:?}", times[3]);
        }
    }
}

#[test]
fn packed_blocks_match_reference_across_history_wraps() {
    let mut data = tables();
    let start = MODELS * BUCKETS * 2 + 256 + 64 + 256 + 64 + 64 + 1024;
    for (i, v) in data[start..start + DICTIONARY * (22 + 40 + 18 + 36)].iter_mut().enumerate() {
        *v = (i as u8).wrapping_mul(71).wrapping_add(13);
    }
    let t = Tables::parse(&data).unwrap();
    let oracle = reference::Tables::parse(&data).unwrap();
    for bc in [1, 3, 4, 5, 6, 7] {
        let (widths, per) = layout(bc);
        for count in [1, 255, 256, 257, 1025] {
            let mut records = random_records(widths, per, count, bc == 7);
            if bc == 6 {
                for record in &mut records {
                    record[30] %= 14;
                }
            }
            let mut src = stream(widths, per, &records);
            src.extend([0xff, 1, 2]);
            let mut want = vec![0; count * if matches!(bc, 1 | 4) { 8 } else { 16 }];
            reference::decode(bc, &src, &mut want, &oracle).unwrap();
            for vector in paths() {
                let mut got = vec![0; want.len()];
                decode_with(bc, &src, &mut got, &t, vector).unwrap();
                assert_eq!(got, want, "BC{bc} count={count} vector={vector}");
            }
        }
    }
}
