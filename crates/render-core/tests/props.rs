//! Property tests: buffer lengths, strides, origins, aliasing between
//! sources, overflow behavior, determinism, fast-path equivalence and
//! counterexample sensitivity.

use render_core::{compose, CoreError, Depth, Params, SourceDesc};

fn desc(w: i32, h: i32, rb: usize, ox: i32, oy: i32) -> SourceDesc {
    SourceDesc {
        width: w,
        height: h,
        row_bytes: rb,
        origin_x: ox,
        origin_y: oy,
    }
}

/// Distinct per-channel pattern for sensitivity checks.
fn pattern(w: i32, h: i32, rb: usize, seed: u8, depth: Depth) -> Vec<u8> {
    let px = depth.pixel_size();
    let mut v = vec![0xEE; rb * h as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let o = y * rb + x * px;
            match depth {
                Depth::Bpp8 => {
                    v[o] = seed.wrapping_add(x as u8); // alpha
                    v[o + 1] = seed.wrapping_mul(3).wrapping_add(x as u8);
                    v[o + 2] = seed.wrapping_mul(5).wrapping_add(y as u8);
                    v[o + 3] = seed.wrapping_mul(7).wrapping_add((x + y) as u8);
                }
                Depth::Bpp16 => {
                    let a = (seed as u16) * 257 + x as u16;
                    let r = (seed as u16) * 101 + x as u16;
                    let g = (seed as u16) * 103 + y as u16;
                    let bch = (seed as u16) * 107 + (x + y) as u16;
                    v[o..o + 2].copy_from_slice(&a.to_ne_bytes());
                    v[o + 2..o + 4].copy_from_slice(&r.to_ne_bytes());
                    v[o + 4..o + 6].copy_from_slice(&g.to_ne_bytes());
                    v[o + 6..o + 8].copy_from_slice(&bch.to_ne_bytes());
                }
            }
        }
    }
    v
}

/// (params, red, green, blue, out) with a padded stride on every plane.
fn base_params(depth: Depth) -> (Params, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let px = depth.pixel_size();
    let rb = 8 * px + 8; // padded stride
    let d = desc(8, 8, rb, 0, 0);
    let p = Params {
        red: d,
        green: d,
        blue: d,
        out: d,
        same_source: false,
    };
    (
        p,
        pattern(8, 8, rb, 0x11, depth),
        pattern(8, 8, rb, 0x22, depth),
        pattern(8, 8, rb, 0x33, depth),
        vec![0xCC; rb * 8],
    )
}

#[test]
fn stride_padding_is_preserved() {
    for depth in [Depth::Bpp8, Depth::Bpp16] {
        let (p, r, g, b, mut out) = base_params(depth);
        compose(depth, &p, &r, &g, &b, &mut out).unwrap();
        let px = depth.pixel_size();
        for y in 0..8usize {
            for tail in (8 * px..p.out.row_bytes).map(|i| y * p.out.row_bytes + i) {
                assert_eq!(out[tail], 0xCC, "padding byte touched at {tail}");
            }
        }
    }
}

#[test]
fn too_short_buffers_fail_closed() {
    let (p, r, g, b, _) = base_params(Depth::Bpp8);
    let mut short = vec![0u8; 4];
    assert_eq!(
        compose(Depth::Bpp8, &p, &r, &g, &b, &mut short).unwrap_err(),
        CoreError::BufferTooSmall
    );
    // A source may also be too short: same failure, before any read/write.
    let (p, r, g, b, mut out) = base_params(Depth::Bpp8);
    let tiny = vec![0u8; 2];
    assert_eq!(
        compose(Depth::Bpp8, &p, &tiny, &g, &b, &mut out).unwrap_err(),
        CoreError::BufferTooSmall
    );
    let _ = (r, g, b);
}

#[test]
fn row_bytes_below_minimum_is_rejected() {
    let (mut p, r, g, b, mut out) = base_params(Depth::Bpp8);
    p.out.row_bytes = 8 * 4 - 1; // one byte short of the pixel row
    assert_eq!(
        compose(Depth::Bpp8, &p, &r, &g, &b, &mut out).unwrap_err(),
        CoreError::BufferTooSmall
    );
}

#[test]
fn zero_geometry_is_invalid() {
    let (mut p, r, g, b, mut out) = base_params(Depth::Bpp8);
    p.out.width = 0;
    assert_eq!(
        compose(Depth::Bpp8, &p, &r, &g, &b, &mut out).unwrap_err(),
        CoreError::InvalidGeometry
    );
    let (mut p, r, g, b, mut out) = base_params(Depth::Bpp8);
    p.red.height = -1;
    assert_eq!(
        compose(Depth::Bpp8, &p, &r, &g, &b, &mut out).unwrap_err(),
        CoreError::InvalidGeometry
    );
}

#[test]
fn huge_values_overflow_without_panicking() {
    // row_bytes beyond the legacy A_long range
    let (mut p, r, g, b, mut out) = base_params(Depth::Bpp8);
    p.out.row_bytes = i32::MAX as usize + 1;
    assert_eq!(
        compose(Depth::Bpp8, &p, &r, &g, &b, &mut out).unwrap_err(),
        CoreError::Overflow
    );
    // width * 4 overflows i32 before any length is touched
    let (mut p, r, g, b, mut out) = base_params(Depth::Bpp8);
    p.out.width = i32::MAX;
    assert_eq!(
        compose(Depth::Bpp8, &p, &r, &g, &b, &mut out).unwrap_err(),
        CoreError::Overflow
    );
}

#[test]
fn origin_shift_invariance() {
    // Moving every plane origin by the same delta must not change the output:
    // only origin differences reach the kernel (legacy off = out - src).
    for depth in [Depth::Bpp8, Depth::Bpp16] {
        let (p, r, g, b, mut out1) = base_params(depth);
        compose(depth, &p, &r, &g, &b, &mut out1).unwrap();
        for d in [(1, 7), (-1000, 3), (12345, -6789)] {
            let mut q = p;
            q.red = desc(
                q.red.width,
                q.red.height,
                q.red.row_bytes,
                q.red.origin_x + d.0,
                q.red.origin_y + d.1,
            );
            q.green = desc(
                q.green.width,
                q.green.height,
                q.green.row_bytes,
                q.green.origin_x + d.0,
                q.green.origin_y + d.1,
            );
            q.blue = desc(
                q.blue.width,
                q.blue.height,
                q.blue.row_bytes,
                q.blue.origin_x + d.0,
                q.blue.origin_y + d.1,
            );
            q.out = desc(
                q.out.width,
                q.out.height,
                q.out.row_bytes,
                q.out.origin_x + d.0,
                q.out.origin_y + d.1,
            );
            let mut out2 = vec![0xCC; out1.len()];
            compose(depth, &q, &r, &g, &b, &mut out2).unwrap();
            assert_eq!(out1, out2, "origin shift {d:?} changed the output");
        }
    }
}

#[test]
fn sources_may_alias_each_other() {
    // Same-time reference sharing: R and G may be the identical buffer.
    let (p, r, _g, b, mut out) = base_params(Depth::Bpp8);
    compose(Depth::Bpp8, &p, &r, &r, &b, &mut out).unwrap();
    // Identical to composing with G's own copy holding identical content.
    let g_copy = r.clone();
    let mut out2 = vec![0xCC; out.len()];
    compose(Depth::Bpp8, &p, &r, &g_copy, &b, &mut out2).unwrap();
    assert_eq!(out, out2);
}

#[test]
fn fast_path_equals_general_composition() {
    // The legacy PF_COPY fast path (same_source, zero offsets, matching size)
    // must produce the same pixels as the general per-pixel path.
    for depth in [Depth::Bpp8, Depth::Bpp16] {
        let px = depth.pixel_size();
        let rb = 8 * px + 8;
        let d = desc(8, 8, rb, 0, 0);
        let src = pattern(8, 8, rb, 0x55, depth);
        let mk = |same| Params {
            red: d,
            green: d,
            blue: d,
            out: d,
            same_source: same,
        };
        let mut o1 = vec![0xCC; rb * 8];
        let mut o2 = vec![0xCC; rb * 8];
        compose(depth, &mk(true), &src, &src, &src, &mut o1).unwrap();
        compose(depth, &mk(false), &src, &src, &src, &mut o2).unwrap();
        assert_eq!(o1, o2);
    }
}

#[test]
fn deterministic_across_runs() {
    let (p, r, g, b, _) = base_params(Depth::Bpp16);
    // Identical poison: stride padding is never written, so comparing runs
    // requires equal initialization (padding is pinned separately).
    let mut o1 = vec![0x5Au8; p.out.row_bytes * 8];
    let mut o2 = vec![0x5Au8; p.out.row_bytes * 8];
    compose(Depth::Bpp16, &p, &r, &g, &b, &mut o1).unwrap();
    compose(Depth::Bpp16, &p, &r, &g, &b, &mut o2).unwrap();
    assert_eq!(o1, o2);
}

#[test]
fn counterexample_channel_swap_changes_output() {
    // Sensitivity: swapping the R and G sources must change the output for
    // these distinct patterns (catches channel-mapping regressions).
    let (p, r, g, b, _) = base_params(Depth::Bpp8);
    let mut o1 = vec![0u8; p.out.row_bytes * 8];
    let mut o2 = vec![0u8; p.out.row_bytes * 8];
    compose(Depth::Bpp8, &p, &r, &g, &b, &mut o1).unwrap();
    compose(Depth::Bpp8, &p, &g, &r, &b, &mut o2).unwrap();
    assert_ne!(o1, o2);
}

#[test]
fn counterexample_alpha_is_max_not_sum() {
    // alpha = max(r.a, g.a, b.a); a sum implementation must fail this.
    let px = 4;
    let rb = px;
    let d = desc(1, 1, rb, 0, 0);
    let mk = |a: u8| vec![a, a, a, a];
    let p = Params {
        red: d,
        green: d,
        blue: d,
        out: d,
        same_source: false,
    };
    let mut out = vec![0u8; px];
    compose(Depth::Bpp8, &p, &mk(10), &mk(20), &mk(30), &mut out).unwrap();
    assert_eq!(out[0], 30, "alpha must be the max across channels");
}

#[test]
fn out_of_bounds_samples_read_as_zero_pixels() {
    // Sources smaller than the output: uncovered area must be the zero pixel
    // (0,0,0,0) - not the input layer, not uninitialized bytes.
    let depth = Depth::Bpp8;
    let out_rb = 6 * 4;
    let out_d = desc(6, 4, out_rb, 0, 0);
    let src_d = desc(2, 2, 2 * 4, 0, 0);
    let src = pattern(2, 2, 2 * 4, 0x7F, depth);
    let p = Params {
        red: src_d,
        green: src_d,
        blue: src_d,
        out: out_d,
        same_source: false,
    };
    let mut out = vec![0xAB; out_rb * 4];
    compose(depth, &p, &src, &src, &src, &mut out).unwrap();
    // pixel (5,3) is out of the 2x2 source -> zero pixel
    let oob = 3 * out_rb + 5 * 4;
    assert_eq!(&out[oob..oob + 4], &[0, 0, 0, 0]);
    // pixel (0,0) is in range -> source pixel
    assert_eq!(&out[0..4], &src[0..4]);
}

#[test]
fn offset_overflow_falls_back_to_red_copy_like_legacy() {
    // Legacy quirk: when out.origin - src.origin overflows i32, Render fell
    // back to PF_COPY of the red source. The core must reproduce that.
    let depth = Depth::Bpp8;
    let px = 4;
    let d = desc(2, 2, 2 * px, 0, 0);
    let r = pattern(2, 2, 2 * px, 0x11, depth);
    let g = pattern(2, 2, 2 * px, 0x22, depth);
    let b = pattern(2, 2, 2 * px, 0x33, depth);
    let p = Params {
        red: d,
        green: desc(2, 2, 2 * px, i32::MAX, i32::MIN), // overflow: out - src exceeds i32
        blue: d,
        out: d,
        same_source: false,
    };
    let mut out = vec![0xCC; 2 * px * 2];
    compose(depth, &p, &r, &g, &b, &mut out).unwrap();
    assert_eq!(&out[0..4], &r[0..4], "fallback must copy the red source");
}
