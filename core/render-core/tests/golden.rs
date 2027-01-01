//! Golden equivalence tests: the Rust core must reproduce, byte for byte, the
//! expected buffers generated from the **unmodified legacy kernel**
//! (`make -C ref golden` -> verify/golden/cases/).
//!
//! Integer depths (8/16bpc) are held to exact equality (SUPERVISION.md 5.3).
//! 32bpc is outside the legacy contract and has no golden fixtures
//! (docs/spec/render-core-contract.md 3).

use std::fs;
use std::path::{Path, PathBuf};

use render_core::{compose, CoreError, Depth, Params, SourceDesc};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn repo_root() -> PathBuf {
    // core/render-core/tests -> repo root
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .unwrap()
}

fn golden_root() -> PathBuf {
    repo_root().join("verify/golden/cases")
}

fn sha256_file(p: &Path) -> String {
    let mut h = Sha256::new();
    h.update(fs::read(p).unwrap());
    format!("{:x}", h.finalize())
}

fn parse_case(dir: &Path) -> (String, u8, Params, u8) {
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    let depth = manifest["depth"].as_u64().unwrap() as u8;
    let src_desc = |ch: &str| -> SourceDesc {
        let size = &manifest["size"][ch];
        let origin = &manifest["origin"][ch];
        SourceDesc {
            width: size[0].as_i64().unwrap() as i32,
            height: size[1].as_i64().unwrap() as i32,
            row_bytes: if ch == "r" {
                manifest["in_stride"][0].as_u64().unwrap() as usize
            } else if ch == "g" {
                manifest["in_stride"][1].as_u64().unwrap() as usize
            } else {
                manifest["in_stride"][2].as_u64().unwrap() as usize
            },
            origin_x: origin[0].as_i64().unwrap() as i32,
            origin_y: origin[1].as_i64().unwrap() as i32,
        }
    };
    let out = SourceDesc {
        width: manifest["width"].as_i64().unwrap() as i32,
        height: manifest["height"].as_i64().unwrap() as i32,
        row_bytes: manifest["out_stride"].as_u64().unwrap() as usize,
        origin_x: manifest["origin"]["out"][0].as_i64().unwrap() as i32,
        origin_y: manifest["origin"]["out"][1].as_i64().unwrap() as i32,
    };
    let params = Params {
        red: src_desc("r"),
        green: src_desc("g"),
        blue: src_desc("b"),
        out,
        same_source: manifest["same_source"].as_bool().unwrap(),
    };
    (
        manifest["case"].as_str().unwrap().to_string(),
        depth,
        params,
        manifest["padding_byte"].as_u64().unwrap() as u8,
    )
}

fn run_case(dir: &Path) {
    let (case, depth_bpc, params, _padding) = parse_case(dir);
    let depth = render_core::depth_from_bpc(depth_bpc).expect("depth in contract");
    let r = fs::read(dir.join("input_r.raw")).unwrap();
    let g = fs::read(dir.join("input_g.raw")).unwrap();
    let b = fs::read(dir.join("input_b.raw")).unwrap();
    let expected = fs::read(dir.join("output_expected.raw")).unwrap();

    // Manifest integrity: sha256 of every raw file must match the fixture.
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    let sha = &manifest["sha256"];
    assert_eq!(
        sha256_file(&dir.join("input_r.raw")),
        sha["input_r"].as_str().unwrap(),
        "{case}: input_r sha256 mismatch"
    );
    assert_eq!(
        sha256_file(&dir.join("input_g.raw")),
        sha["input_g"].as_str().unwrap(),
        "{case}: input_g sha256 mismatch"
    );
    assert_eq!(
        sha256_file(&dir.join("input_b.raw")),
        sha["input_b"].as_str().unwrap(),
        "{case}: input_b sha256 mismatch"
    );
    assert_eq!(
        sha256_file(&dir.join("output_expected.raw")),
        sha["expected"].as_str().unwrap(),
        "{case}: expected sha256 mismatch"
    );

    // Initialize the output with the same padding byte the reference harness
    // uses (0xCC). Byte-for-byte equality then proves: every expected pixel
    // is written, and stride padding is left untouched (the reference never
    // writes padding either - see props::stride_padding_is_preserved for the
    // explicit preservation assertion).
    let mut out = vec![0xCCu8; expected.len()];
    compose(depth, &params, &r, &g, &b, &mut out).unwrap();

    // Report and assert: exact byte equality for integer depths.
    let mut diff_bytes = 0usize;
    let mut max_abs_err = 0usize;
    let mut first_diff = None;
    for (i, (a, e)) in out.iter().zip(expected.iter()).enumerate() {
        if a != e {
            diff_bytes += 1;
            max_abs_err = max_abs_err.max(a.abs_diff(*e) as usize);
            if first_diff.is_none() {
                first_diff = Some(i);
            }
        }
    }
    assert_eq!(
        out, expected,
        "{case} d{depth_bpc}: golden mismatch at byte index {first_diff:?} (max_abs_err={max_abs_err}, diff_bytes={diff_bytes})"
    );
    // The fixture declares exact equality (max_abs_err/diff_pixels/nonfinite = 0).
    assert_eq!(manifest["max_abs_err"].as_i64(), Some(0));
    assert_eq!(manifest["diff_pixels"].as_i64(), Some(0));
    assert_eq!(manifest["nonfinite"].as_i64(), Some(0));
}

#[test]
fn golden_exact_equality_all_cases() {
    let root = golden_root();
    let mut dirs: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    assert!(
        dirs.len() >= 12,
        "expected >= 12 golden cases (6 conditions x 2 depths), found {}",
        dirs.len()
    );
    for dir in dirs {
        run_case(&dir);
    }
}

#[test]
fn golden_error_paths_do_not_panic() {
    // Parsing every case must never panic even for depth codes outside the
    // contract (32bpc has no fixtures; depth_from_bpc must reject it).
    assert!(render_core::depth_from_bpc(32).is_none());
    assert_eq!(render_core::depth_from_bpc(8), Some(Depth::Bpp8));
    assert_eq!(render_core::depth_from_bpc(16), Some(Depth::Bpp16));
}

#[test]
fn short_output_buffer_is_rejected_not_ub() {
    // A truncated buffer must fail closed before any pixel is touched.
    let root = golden_root();
    let dir = root.join("three_times_distinct.d8");
    let (_case, _depth, params, _pad) = parse_case(&dir);
    let r = fs::read(dir.join("input_r.raw")).unwrap();
    let g = fs::read(dir.join("input_g.raw")).unwrap();
    let b = fs::read(dir.join("input_b.raw")).unwrap();
    let mut out = vec![0u8; 16]; // far too short
    let err = compose(Depth::Bpp8, &params, &r, &g, &b, &mut out).unwrap_err();
    assert_eq!(err, CoreError::BufferTooSmall);
}
