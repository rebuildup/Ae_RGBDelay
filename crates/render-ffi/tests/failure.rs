//! FFI failure-injection tests: null arguments, invalid geometry, short
//! buffers, unsupported depths, misalignment, output/source aliasing, huge
//! values (overflow) and panic containment. Every path must return a typed
//! `AcStatus` (mirrored to `*err` when non-null) and must never unwind, abort
//! or touch memory it does not own.

use rgbdelay_render::{AcBuffer, AcGeometry, AcParams, AcSource, AcStatus};

fn geom(w: u32, h: u32, rb: usize) -> AcGeometry {
    AcGeometry {
        width: w,
        height: h,
        row_bytes: rb,
    }
}

/// One test fixture: four owned pixel buffers plus their AcBuffer metadata
/// structs. The AcBuffer values must outlive the AcParams built from them,
/// so tests keep them as locals and only then take pointers. The pixel-data
/// fields are not read directly; they own the memory the AcBuffer ptrs point
/// into for the whole call.
#[allow(dead_code)]
struct Fixture {
    r: Vec<u8>,
    g: Vec<u8>,
    b: Vec<u8>,
    o: Vec<u8>,
    out: AcBuffer,
    red: AcBuffer,
    green: AcBuffer,
    blue: AcBuffer,
}

fn fixture(depth: u8) -> Fixture {
    let px = if depth == 8 { 4 } else { 8 };
    let rb = 4 * px;
    let mut r = vec![1u8; rb * 4];
    let mut g = vec![2u8; rb * 4];
    let mut b = vec![3u8; rb * 4];
    let mut o = vec![0u8; rb * 4];
    Fixture {
        out: AcBuffer {
            ptr: o.as_mut_ptr(),
            geom: geom(4, 4, rb),
            depth,
        },
        red: AcBuffer {
            ptr: r.as_mut_ptr(),
            geom: geom(4, 4, rb),
            depth,
        },
        green: AcBuffer {
            ptr: g.as_mut_ptr(),
            geom: geom(4, 4, rb),
            depth,
        },
        blue: AcBuffer {
            ptr: b.as_mut_ptr(),
            geom: geom(4, 4, rb),
            depth,
        },
        r,
        g,
        b,
        o,
    }
}

fn make_params(f: &mut Fixture) -> AcParams {
    AcParams {
        red: AcSource {
            buf: &mut f.red,
            origin_x: 0,
            origin_y: 0,
        },
        green: AcSource {
            buf: &mut f.green,
            origin_x: 0,
            origin_y: 0,
        },
        blue: AcSource {
            buf: &mut f.blue,
            origin_x: 0,
            origin_y: 0,
        },
        out_origin_x: 0,
        out_origin_y: 0,
        same_source: 0,
    }
}

fn frame(params: *const AcParams, output: *mut AcBuffer) -> (AcStatus, Option<AcStatus>) {
    let mut err = AcStatus::Internal;
    // SAFETY: test-owned buffers, valid for the whole call per the fixture.
    let status = unsafe { rgbdelay_render::rgbdelay_render_frame(params, output, &mut err) };
    (status, Some(err))
}

#[test]
fn ok_path_roundtrip() {
    let mut f = fixture(8);
    let p = make_params(&mut f);
    let (status, err) = frame(&p, &mut f.out);
    assert_eq!(status, AcStatus::Ok);
    assert_eq!(err, Some(AcStatus::Ok));
}

#[test]
fn null_arguments() {
    let mut f = fixture(8);
    let p = make_params(&mut f);
    let mut err = AcStatus::Internal;
    // SAFETY: null inputs are handled before any dereference.
    assert_eq!(
        unsafe { rgbdelay_render::rgbdelay_render_frame(std::ptr::null(), &mut f.out, &mut err) },
        AcStatus::NullArgument
    );
    assert_eq!(err, AcStatus::NullArgument);
    // SAFETY: output null is a documented failure path.
    assert_eq!(
        unsafe { rgbdelay_render::rgbdelay_render_frame(&p, std::ptr::null_mut(), &mut err) },
        AcStatus::NullArgument
    );
    assert_eq!(err, AcStatus::NullArgument);
    // SAFETY: a null err slot must be tolerated.
    assert_eq!(
        unsafe {
            rgbdelay_render::rgbdelay_render_frame(
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        AcStatus::NullArgument
    );

    let mut p_null = p;
    p_null.red.buf = std::ptr::null_mut();
    assert_eq!(frame(&p_null, &mut f.out).0, AcStatus::NullArgument);
}

#[test]
fn null_buffer_ptr_is_rejected() {
    let mut f = fixture(8);
    let mut p = make_params(&mut f);
    f.red.ptr = std::ptr::null_mut();
    let _ = &mut p;
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::NullArgument);
}

#[test]
fn invalid_geometry_is_rejected() {
    let mut f = fixture(8);
    let mut p = make_params(&mut f);
    f.red.geom.width = 0;
    let _ = &mut p;
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::InvalidGeometry);

    let mut f = fixture(8);
    let p = make_params(&mut f);
    f.out.geom.height = 0;
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::InvalidGeometry);
}

#[test]
fn short_row_bytes_is_rejected() {
    let mut f = fixture(8);
    let p = make_params(&mut f);
    f.out.geom.row_bytes = 15; // 4 px * 4 bytes needs 16
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::BufferTooSmall);
}

#[test]
fn unsupported_depths_are_rejected() {
    // 32bpc is outside the legacy contract.
    let mut f = fixture(32);
    let p = make_params(&mut f);
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::UnsupportedDepth);

    // mixed depths are rejected: keep the green buffer metadata valid for
    // depth 16 (2x2, row_bytes 16 within its 64-byte allocation) so the
    // rejection comes from the depth mismatch itself, not from validation.
    let mut f = fixture(8);
    let p = make_params(&mut f);
    f.green.depth = 16;
    f.green.geom = AcGeometry {
        width: 2,
        height: 2,
        row_bytes: 16,
    };
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::UnsupportedDepth);
}

#[test]
fn misaligned_depth16_buffer_is_rejected() {
    // depth16 needs at least 2-byte alignment: point a buffer at an odd address.
    // SAFETY: the vec is 1 byte larger than needed, so ptr+1 stays in bounds
    // for the whole call; validation fails before any pixel dereference.
    let mut backing = vec![0u8; 16 * 4 + 1];
    let mut f = fixture(16);
    f.red.ptr = unsafe { backing.as_mut_ptr().add(1) };
    let p = make_params(&mut f);
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::Misaligned);
}

#[test]
fn source_output_aliasing_is_rejected() {
    let mut f = fixture(8);
    let p = make_params(&mut f);
    // Output aliases the red source (same allocation).
    f.out.ptr = f.red.ptr;
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::Aliased);
}

#[test]
fn source_aliasing_each_other_is_allowed() {
    // Same-time reference sharing: all three channels on one buffer must work.
    let mut f = fixture(8);
    let mut p = make_params(&mut f);
    p.green.buf = &mut f.red;
    p.blue.buf = &mut f.red;
    p.same_source = 1;
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::Ok);
}

#[test]
fn huge_values_overflow_without_panicking() {
    // row_bytes * height must overflow-check in u64 before any slice exists.
    let mut f = fixture(8);
    let p = make_params(&mut f);
    f.out.geom.width = u32::MAX;
    f.out.geom.height = u32::MAX;
    f.out.geom.row_bytes = usize::MAX / 2;
    assert_eq!(frame(&p, &mut f.out).0, AcStatus::Overflow);
}

#[test]
fn err_slot_always_mirrors_the_returned_status() {
    let mut f = fixture(8);
    let p = make_params(&mut f);
    f.out.geom.row_bytes = 1; // BufferTooSmall
    let (status, err) = frame(&p, &mut f.out);
    assert_eq!(status, AcStatus::BufferTooSmall);
    assert_eq!(err, Some(AcStatus::BufferTooSmall));
}
