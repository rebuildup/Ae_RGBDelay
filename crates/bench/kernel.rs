//! Kernel benches: Rust core vs the legacy reference harness (compiled via
//! the cc crate at -O2, called through its C ABI) on identical inputs.
//!
//! Loads (per SUPERVISION.md 5.4): 1080p (1920x1080) and 4K (3840x2160),
//! each in two variants - a light load (same_source fast path; the legacy
//! Render took the PF_COPY fast path) and a heavy load (three distinct
//! reference times with differing origins and extents, forcing per-pixel
//! bounds-checked composition) - at depths 8 and 16bpc.
//! Warmup + repeated iterations are handled by criterion.
//!
//! Before timing, each configuration is checked once for byte equality
//! (Rust core vs reference) - a bench that renders different pixels is a
//! failed bench, not a faster one.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion, SamplingMode};
use render_core::{compose, Depth, Params, SourceDesc};

#[link(name = "rgbdelay_ref")]
extern "C" {
    fn rgbdelay_ref_compose(
        depth: i32,
        r_data: *const u8,
        r_w: i32,
        r_h: i32,
        r_rb: i64,
        r_ox: i32,
        r_oy: i32,
        g_data: *const u8,
        g_w: i32,
        g_h: i32,
        g_rb: i64,
        g_ox: i32,
        g_oy: i32,
        b_data: *const u8,
        b_w: i32,
        b_h: i32,
        b_rb: i64,
        b_ox: i32,
        b_oy: i32,
        out_data: *mut u8,
        out_w: i32,
        out_h: i32,
        out_rb: i64,
        out_ox: i32,
        out_oy: i32,
        same_source: i32,
    ) -> i32;
}

#[derive(Clone)]
struct Plane {
    data: Vec<u8>,
    w: i32,
    h: i32,
    rb: usize,
    ox: i32,
    oy: i32,
}

fn fill(p: &mut Plane, depth: Depth, seed: u64) {
    let px = depth.pixel_size();
    for y in 0..p.h as usize {
        for x in 0..p.w as usize {
            let o = y * p.rb + x * px;
            let v = ((seed + x as u64 * 31 + y as u64 * 17) % 256) as u8;
            match depth {
                Depth::Bpp8 => {
                    p.data[o] = v;
                    p.data[o + 1] = v.wrapping_mul(3);
                    p.data[o + 2] = v.wrapping_mul(5);
                    p.data[o + 3] = v.wrapping_mul(7);
                }
                Depth::Bpp16 => {
                    let a = (v as u16) * 257;
                    p.data[o..o + 2].copy_from_slice(&a.to_ne_bytes());
                    p.data[o + 2..o + 4].copy_from_slice(&(a / 3).to_ne_bytes());
                    p.data[o + 4..o + 6].copy_from_slice(&(a / 5).to_ne_bytes());
                    p.data[o + 6..o + 8].copy_from_slice(&(a / 7).to_ne_bytes());
                }
            }
        }
    }
}

fn plane(w: i32, h: i32, pad: usize, ox: i32, oy: i32, depth: Depth, seed: u64) -> Plane {
    let rb = w as usize * depth.pixel_size() + pad;
    let mut p = Plane {
        data: vec![0; rb * h as usize],
        w,
        h,
        rb,
        ox,
        oy,
    };
    fill(&mut p, depth, seed);
    p
}

struct Config {
    name: &'static str,
    depth: Depth,
    w: i32,
    h: i32,
    heavy: bool,
}

fn params_for(cfg: &Config, r: &Plane, g: &Plane, b: &Plane, same_source: bool) -> Params {
    let sd = |p: &Plane| SourceDesc {
        width: p.w,
        height: p.h,
        row_bytes: p.rb,
        origin_x: p.ox,
        origin_y: p.oy,
    };
    Params {
        red: sd(r),
        green: sd(g),
        blue: sd(b),
        out: SourceDesc {
            width: cfg.w,
            height: cfg.h,
            row_bytes: cfg.w as usize * cfg.depth.pixel_size() + 16,
            origin_x: 0,
            origin_y: 0,
        },
        same_source,
    }
}

fn ref_compose(cfg: &Config, p: &Params, r: &Plane, g: &Plane, b: &Plane, out: &mut [u8]) -> i32 {
    let d = match cfg.depth {
        Depth::Bpp8 => 8,
        Depth::Bpp16 => 16,
    };
    unsafe {
        rgbdelay_ref_compose(
            d,
            r.data.as_ptr(),
            r.w,
            r.h,
            r.rb as i64,
            r.ox,
            r.oy,
            g.data.as_ptr(),
            g.w,
            g.h,
            g.rb as i64,
            g.ox,
            g.oy,
            b.data.as_ptr(),
            b.w,
            b.h,
            b.rb as i64,
            b.ox,
            b.oy,
            out.as_mut_ptr(),
            cfg.w,
            cfg.h,
            p.out.row_bytes as i64,
            p.out.origin_x,
            p.out.origin_y,
            p.same_source as i32,
        )
    }
}

fn check_equality(cfg: &Config, p: &Params, r: &Plane, g: &Plane, b: &Plane) {
    let mut out_rust = vec![0xCCu8; p.out.row_bytes * cfg.h as usize];
    let mut out_ref = vec![0xCCu8; p.out.row_bytes * cfg.h as usize];
    compose(cfg.depth, p, &r.data, &g.data, &b.data, &mut out_rust)
        .expect("rust compose must succeed");
    let rc = ref_compose(cfg, p, r, g, b, &mut out_ref);
    assert_eq!(rc, 0, "reference compose failed");
    assert_eq!(
        out_rust,
        out_ref,
        "bench config {} d{}: Rust core and reference differ",
        cfg.name,
        match cfg.depth {
            Depth::Bpp8 => 8,
            Depth::Bpp16 => 16,
        }
    );
}

fn bench_config(c: &mut Criterion, cfg: &Config) {
    let heavy = cfg.heavy;
    let out_rb = cfg.w as usize * cfg.depth.pixel_size() + 16;
    let (r, g, b, same_source) = if heavy {
        // Three distinct reference times with differing origins/extents:
        // per-pixel bounds-checked composition everywhere.
        (
            plane(cfg.w / 2 + 64, cfg.h / 2 + 32, 24, -8, -4, cfg.depth, 1),
            plane(cfg.w - 128, cfg.h - 16, 32, 3, 2, cfg.depth, 2),
            plane(cfg.w, cfg.h, 40, 10, 6, cfg.depth, 3),
            false,
        )
    } else {
        // All channels resolve to the current time: legacy PF_COPY fast path.
        let shared = plane(cfg.w, cfg.h, 16, 0, 0, cfg.depth, 1);
        (shared.clone(), shared.clone(), shared.clone(), true)
    };
    let params = params_for(cfg, &r, &g, &b, same_source);
    check_equality(cfg, &params, &r, &g, &b);

    let depth_tag = match cfg.depth {
        Depth::Bpp8 => "d8",
        Depth::Bpp16 => "d16",
    };
    let load_tag = if heavy { "heavy" } else { "light" };
    let mut group = c.benchmark_group(format!("{}_{}_{}", cfg.name, load_tag, depth_tag));
    group.sampling_mode(SamplingMode::Flat);
    group.sample_size(20);

    group.bench_function("rust_core", |bencher| {
        bencher.iter(|| {
            let mut out = vec![0u8; out_rb * cfg.h as usize];
            compose(
                black_box(cfg.depth),
                black_box(&params),
                black_box(&r.data),
                black_box(&g.data),
                black_box(&b.data),
                black_box(&mut out),
            )
            .unwrap();
            black_box(&out);
        })
    });

    group.bench_function("ref_harness", |bencher| {
        bencher.iter(|| {
            let mut out = vec![0u8; out_rb * cfg.h as usize];
            let rc = ref_compose(
                cfg,
                black_box(&params),
                black_box(&r),
                black_box(&g),
                black_box(&b),
                black_box(&mut out),
            );
            assert_eq!(rc, 0);
            black_box(&out);
        })
    });

    group.finish();
}

fn kernel_benches(c: &mut Criterion) {
    for &(w, h) in &[(1920, 1080), (3840, 2160)] {
        let name: &'static str = if w == 1920 { "1080p" } else { "4k" };
        for depth in [Depth::Bpp8, Depth::Bpp16] {
            for heavy in [false, true] {
                bench_config(
                    c,
                    &Config {
                        name,
                        depth,
                        w,
                        h,
                        heavy,
                    },
                );
            }
        }
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default().warm_up_time(std::time::Duration::from_millis(1000));
    targets = kernel_benches
}
criterion_main!(benches);
