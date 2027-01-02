//! FFI golden tests: end-to-end through the C ABI. The same golden fixtures
//! used by render-core (generated from the unmodified legacy kernel) must be
//! reproduced byte-for-byte through `rgbdelay_render_frame`, including the
//! stride padding and the same-source fast path.

use std::fs;
use std::path::{Path, PathBuf};

use rgbdelay_render::{AcBuffer, AcGeometry, AcParams, AcSource, AcStatus};
use serde_json::Value;

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../verify/golden/cases")
        .canonicalize()
        .unwrap()
}

fn run_case_through_ffi(dir: &Path) {
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    let depth = manifest["depth"].as_u64().unwrap() as u8;
    let r = fs::read(dir.join("input_r.raw")).unwrap();
    let g = fs::read(dir.join("input_g.raw")).unwrap();
    let b = fs::read(dir.join("input_b.raw")).unwrap();
    let expected = fs::read(dir.join("output_expected.raw")).unwrap();

    let size = |ch: &str| {
        let v = &manifest["size"][ch];
        (v[0].as_i64().unwrap() as u32, v[1].as_i64().unwrap() as u32)
    };
    let origin = |ch: &str| {
        let v = &manifest["origin"][ch];
        (v[0].as_i64().unwrap() as i32, v[1].as_i64().unwrap() as i32)
    };
    let stride = |i: usize| manifest["in_stride"][i].as_u64().unwrap() as usize;
    let out_stride = manifest["out_stride"].as_u64().unwrap() as usize;
    let out_wh = (
        manifest["width"].as_i64().unwrap() as u32,
        manifest["height"].as_i64().unwrap() as u32,
    );

    // Buffers must stay in place while the FFI call runs; keep them in scope.
    let mut rm = r.clone();
    let mut gm = g.clone();
    let mut bm = b.clone();
    // Same padding byte as the reference fixtures: byte-for-byte equality
    // also proves stride padding is left untouched.
    let mut out = vec![0xCCu8; expected.len()];

    let rbuf = AcBuffer {
        ptr: rm.as_mut_ptr(),
        geom: AcGeometry {
            width: size("r").0,
            height: size("r").1,
            row_bytes: stride(0),
        },
        depth,
    };
    let gbuf = AcBuffer {
        ptr: gm.as_mut_ptr(),
        geom: AcGeometry {
            width: size("g").0,
            height: size("g").1,
            row_bytes: stride(1),
        },
        depth,
    };
    let bbuf = AcBuffer {
        ptr: bm.as_mut_ptr(),
        geom: AcGeometry {
            width: size("b").0,
            height: size("b").1,
            row_bytes: stride(2),
        },
        depth,
    };
    let obuf = AcBuffer {
        ptr: out.as_mut_ptr(),
        geom: AcGeometry {
            width: out_wh.0,
            height: out_wh.1,
            row_bytes: out_stride,
        },
        depth,
    };
    let (r_ox, r_oy) = origin("r");
    let (g_ox, g_oy) = origin("g");
    let (b_ox, b_oy) = origin("b");
    let (o_ox, o_oy) = origin("out");
    let same = manifest["same_source"].as_bool().unwrap() as u8;

    let params = AcParams {
        red: AcSource {
            buf: &rbuf as *const AcBuffer as *mut AcBuffer,
            origin_x: r_ox,
            origin_y: r_oy,
        },
        green: AcSource {
            buf: &gbuf as *const AcBuffer as *mut AcBuffer,
            origin_x: g_ox,
            origin_y: g_oy,
        },
        blue: AcSource {
            buf: &bbuf as *const AcBuffer as *mut AcBuffer,
            origin_x: b_ox,
            origin_y: b_oy,
        },
        out_origin_x: o_ox,
        out_origin_y: o_oy,
        same_source: same,
    };

    let mut err = AcStatus::Internal;
    // SAFETY: all buffers are owned above, valid for row_bytes * height bytes
    // for the whole call, aligned, and no source aliases the output.
    let status = unsafe {
        rgbdelay_render::rgbdelay_render_frame(
            &params,
            &obuf as *const AcBuffer as *mut AcBuffer,
            &mut err,
        )
    };
    assert_eq!(status, AcStatus::Ok, "case {:?}", dir);
    assert_eq!(err, AcStatus::Ok);
    if out != expected {
        let first = out
            .iter()
            .zip(expected.iter())
            .enumerate()
            .find(|(_, (a, e))| a != e)
            .map(|(i, _)| i);
        panic!("FFI golden mismatch in {:?} at byte index {:?}", dir, first);
    }
}

#[test]
fn golden_through_ffi_all_cases() {
    let root = golden_root();
    let mut dirs: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    assert!(dirs.len() >= 12);
    for dir in dirs {
        run_case_through_ffi(&dir);
    }
}
