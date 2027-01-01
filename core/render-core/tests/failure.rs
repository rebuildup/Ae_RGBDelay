//! Failure-injection tests at the core (slice) level: every documented failure
//! mode must return a typed error and never panic, read out of bounds, or
//! write into a too-short buffer. Pointer-level failure injection
//! (null/misaligned/aliased/panic) lives in render-ffi.

use render_core::{compose, CoreError, Depth, Params, SourceDesc};

fn d(w: i32, h: i32, rb: usize) -> SourceDesc {
    SourceDesc {
        width: w,
        height: h,
        row_bytes: rb,
        origin_x: 0,
        origin_y: 0,
    }
}

#[test]
fn null_equivalent_empty_sources_are_rejected() {
    // At slice level the "null buffer" equivalent is a zero-length slice,
    // which cannot satisfy any positive geometry.
    let p = Params {
        red: d(1, 1, 4),
        green: d(1, 1, 4),
        blue: d(1, 1, 4),
        out: d(1, 1, 4),
        same_source: false,
    };
    let empty: [u8; 0] = [];
    let mut out = [0u8; 4];
    assert_eq!(
        compose(Depth::Bpp8, &p, &empty, &empty, &empty, &mut out).unwrap_err(),
        CoreError::BufferTooSmall
    );
}

#[test]
fn every_core_error_is_reachable_and_typed() {
    let p_ok = Params {
        red: d(2, 2, 8),
        green: d(2, 2, 8),
        blue: d(2, 2, 8),
        out: d(2, 2, 8),
        same_source: false,
    };
    let src = [1u8; 16];
    let mut out = [0u8; 16];

    // BufferTooSmall: row_bytes below the pixel row.
    let mut p = p_ok;
    p.out.row_bytes = 7;
    assert_eq!(
        compose(Depth::Bpp8, &p, &src, &src, &src, &mut out).unwrap_err(),
        CoreError::BufferTooSmall
    );

    // InvalidGeometry: zero extent.
    let mut p = p_ok;
    p.blue.height = 0;
    assert_eq!(
        compose(Depth::Bpp8, &p, &src, &src, &src, &mut out).unwrap_err(),
        CoreError::InvalidGeometry
    );

    // Overflow: row_bytes beyond the legacy A_long range.
    let mut p = p_ok;
    p.green.row_bytes = i32::MAX as usize + 1;
    assert_eq!(
        compose(Depth::Bpp8, &p, &src, &src, &src, &mut out).unwrap_err(),
        CoreError::Overflow
    );
}

#[test]
fn failure_injection_never_touches_output() {
    // When validation fails, the output buffer must stay untouched.
    let mut p = Params {
        red: d(2, 2, 8),
        green: d(2, 2, 8),
        blue: d(2, 2, 8),
        out: d(2, 2, 8),
        same_source: false,
    };
    p.red.row_bytes = 3; // invalid: below pixel row
    let src = [1u8; 16];
    let mut out = [0xAAu8; 16];
    assert!(compose(Depth::Bpp8, &p, &src, &src, &src, &mut out).is_err());
    assert!(
        out.iter().all(|&b| b == 0xAA),
        "output must be untouched on failure"
    );
}

#[test]
fn truncated_slice_boundaries_are_exact() {
    // row_bytes * height exactly equal to the slice length must succeed;
    // one byte short must fail. Off-by-one in either direction is a bug.
    let p = Params {
        red: d(2, 2, 8),
        green: d(2, 2, 8),
        blue: d(2, 2, 8),
        out: d(2, 2, 8),
        same_source: false,
    };
    let src = [7u8; 16];
    let mut exact = [0u8; 16];
    compose(Depth::Bpp8, &p, &src, &src, &src, &mut exact).unwrap();
    let mut short = [0u8; 15];
    assert_eq!(
        compose(Depth::Bpp8, &p, &src, &src, &src, &mut short).unwrap_err(),
        CoreError::BufferTooSmall
    );
}
