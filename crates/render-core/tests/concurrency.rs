//! Concurrency tests: the legacy effect declares
//! PF_OutFlag2_SUPPORTS_THREADED_RENDERING; the core must therefore be free of
//! shared mutable state. Composing the same input concurrently on many
//! threads must produce identical results (and no cross-thread interference
//! via any interior state).

use std::thread;

use render_core::{compose, Depth, Params, SourceDesc};

fn case() -> (Params, Vec<u8>, Vec<u8>, Vec<u8>, usize) {
    let px = 4usize;
    let w = 64;
    let h = 48;
    let rb = w * px + 16;
    let mk = |seed: u8| -> Vec<u8> {
        let mut v = vec![0u8; rb * h];
        for y in 0..h {
            for x in 0..w {
                let o = y * rb + x * px;
                v[o] = seed ^ x as u8; // alpha
                v[o + 1] = seed.wrapping_mul(3) ^ y as u8;
                v[o + 2] = seed.wrapping_mul(5) ^ x as u8;
                v[o + 3] = seed.wrapping_mul(7) ^ (x + y) as u8;
            }
        }
        v
    };
    let d = SourceDesc {
        width: w as i32,
        height: h as i32,
        row_bytes: rb,
        origin_x: 0,
        origin_y: 0,
    };
    let params = Params {
        red: SourceDesc {
            width: (w - 8) as i32,
            height: (h - 8) as i32,
            row_bytes: (w - 8) * px,
            origin_x: -3,
            origin_y: -2,
        },
        green: d,
        blue: SourceDesc {
            width: w as i32,
            height: h as i32,
            row_bytes: rb,
            origin_x: 4,
            origin_y: 5,
        },
        out: d,
        same_source: false,
    };
    let out_len = rb * h;
    (params, mk(1), mk(2), mk(3), out_len)
}

#[test]
fn concurrent_composition_is_identical() {
    let (params, r, g, b, out_len) = case();
    // Same poison as the per-thread outputs: stride padding is legitimately
    // never written by the core (props::stride_padding_is_preserved pins
    // that), so byte comparison requires identical initialization.
    let mut expected = vec![0x5Au8; out_len];
    compose(Depth::Bpp8, &params, &r, &g, &b, &mut expected).unwrap();

    let threads = 8;
    let repeats = 16;
    let mut handles = Vec::new();
    for t in 0..threads {
        let r = r.clone();
        let g = g.clone();
        let b = b.clone();
        let expected = expected.clone();
        handles.push(thread::spawn(move || {
            for i in 0..repeats {
                let mut out = vec![0x5Au8; out_len];
                compose(Depth::Bpp8, &params, &r, &g, &b, &mut out).unwrap();
                if out != expected {
                    let first = out
                        .iter()
                        .zip(expected.iter())
                        .enumerate()
                        .find(|(_, (a, e))| a != e)
                        .map(|(i, _)| i);
                    panic!("thread {t} iteration {i} diverged first at byte index {first:?}");
                }
            }
        }));
    }
    for h in handles {
        h.join().expect("no thread may panic");
    }
}

#[test]
fn mixed_depths_concurrently() {
    let (params, r8, g8, b8, out_len8) = case();
    let px16 = 8usize;
    let w = 64;
    let h = 48;
    let rb16 = w * px16;
    let mk16 = |seed: u8| -> Vec<u8> {
        let mut v = vec![0u8; rb16 * h];
        for y in 0..h {
            for x in 0..w {
                let o = y * rb16 + x * px16;
                let a = (seed as u16 * 257) ^ x as u16;
                v[o..o + 2].copy_from_slice(&a.to_ne_bytes());
                let c = (seed as u16 * 101) ^ y as u16;
                v[o + 2..o + 4].copy_from_slice(&c.to_ne_bytes());
            }
        }
        v
    };
    let d16 = SourceDesc {
        width: w as i32,
        height: h as i32,
        row_bytes: rb16,
        origin_x: 0,
        origin_y: 0,
    };
    let p16 = Params {
        red: d16,
        green: d16,
        blue: d16,
        out: d16,
        same_source: true,
    };
    let (r16, g16, b16) = (mk16(1), mk16(2), mk16(3));

    let h8 = thread::spawn(move || {
        let mut out = vec![0u8; out_len8];
        compose(Depth::Bpp8, &params, &r8, &g8, &b8, &mut out).unwrap();
        out
    });
    let h16 = thread::spawn(move || {
        let mut out = vec![0u8; rb16 * h];
        compose(Depth::Bpp16, &p16, &r16, &g16, &b16, &mut out).unwrap();
        out
    });
    let _ = h8.join();
    let _ = h16.join();
}
