//! C ABI boundary for the RGBDelay render core (SUPERVISION.md 5.2 skeleton
//! idioms; product-specific `AcParams` and dispatch).
//!
//! The C++ host layer keeps: SDK calls, PF_CHECKOUT_PARAM/PF_CHECKIN_PARAM and
//! layer lifetime, time resolution, same-time reference sharing, LayerDef
//! pointer identity (-> `same_source`), depth detection. This crate owns:
//! buffer metadata validation, the catch_unwind containment, and dispatch
//! into render-core.
//!
//! Depth 32bpc is outside the legacy contract (no PF_OutFlag2_FLOAT_COLOR_AWARE)
//! and is rejected with `AcStatus::UnsupportedDepth`.

use std::panic::{catch_unwind, AssertUnwindSafe};

/// Depth codes (must match host layer mapping). 32 is NOT supported by the
/// legacy contract and is rejected.
pub const AC_DEPTH_8: u8 = 8;
pub const AC_DEPTH_16: u8 = 16;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcGeometry {
    pub width: u32,
    pub height: u32,
    /// Bytes per row. Must be >= width * pixel_size. Any padding is preserved.
    pub row_bytes: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcBuffer {
    pub ptr: *mut u8,
    pub geom: AcGeometry,
    /// Logical 4-channel premultiplied (A, R, G, B components). Physical
    /// memory order is AE-native PF_Pixel {alpha, red, green, blue} (ARGB),
    /// passed through with NO swizzle - bit-identical to the legacy kernel
    /// (depth 16: u16 x4 on the AE 0..32768 scale).
    pub depth: u8,
}

/// One resolved channel source: a buffer plus its plane origin (the legacy
/// `PF_LayerDef` origin_x/origin_y), in effect-local coordinates.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcSource {
    pub buf: *mut AcBuffer,
    /// PF_LayerDef::origin_x (A_long, 32-bit).
    pub origin_x: i32,
    /// PF_LayerDef::origin_y.
    pub origin_y: i32,
}

/// Product-specific render parameters. The three sources are the images the
/// host resolved for the R/G/B reference times; sources may be the identical
/// buffer (same-time reference sharing) - only source/output aliasing is
/// rejected.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcParams {
    pub red: AcSource,
    pub green: AcSource,
    pub blue: AcSource,
    /// Output plane origin (PF_LayerDef origin of the output world).
    pub out_origin_x: i32,
    pub out_origin_y: i32,
    /// 1 when the host resolved all three channels to the identical
    /// `PF_LayerDef` (legacy fast-path precondition).
    pub same_source: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcStatus {
    Ok = 0,
    NullArgument = 1,
    InvalidGeometry = 2,
    BufferTooSmall = 3,
    UnsupportedDepth = 4,
    Misaligned = 5,
    Aliased = 6,
    Overflow = 7,
    Panic = 8,
    Internal = 9,
}

#[inline]
fn pixel_size(depth: u8) -> Result<usize, AcStatus> {
    match depth {
        AC_DEPTH_8 => Ok(4),
        AC_DEPTH_16 => Ok(8),
        _ => Err(AcStatus::UnsupportedDepth),
    }
}

struct BufferInfo {
    ptr: *mut u8,
    width: u32,
    height: u32,
    row_bytes: usize,
    total: usize,
}

/// Validate one buffer's metadata (never dereferences).
///
/// Zero extents are rejected with `AcStatus::InvalidGeometry`: an intentional
/// fail-closed hardening over the legacy behavior (the old kernel iterated an
/// empty area and returned success/no-op). Documented deviation in
/// docs/spec/render-core-contract.md (6); unreachable from AE, which never
/// hands an effect a zero-area world.
///
/// SAFETY: the caller guarantees `buf` points to a valid `AcBuffer` for the
/// duration of this call; this function only reads the metadata struct.
unsafe fn validate_buffer(buf: &AcBuffer) -> Result<BufferInfo, AcStatus> {
    if buf.ptr.is_null() {
        return Err(AcStatus::NullArgument);
    }
    let px = pixel_size(buf.depth)?;
    if buf.geom.width == 0 || buf.geom.height == 0 {
        return Err(AcStatus::InvalidGeometry);
    }
    // Overflow-checked row size and total size.
    let min_row = (buf.geom.width as usize)
        .checked_mul(px)
        .ok_or(AcStatus::Overflow)?;
    if buf.geom.row_bytes < min_row {
        return Err(AcStatus::BufferTooSmall);
    }
    let total = (buf.geom.row_bytes as u64)
        .checked_mul(buf.geom.height as u64)
        .ok_or(AcStatus::Overflow)?;
    if total > usize::MAX as u64 {
        return Err(AcStatus::Overflow);
    }
    // Alignment: at least 2-byte for depth16, byte-aligned for depth8.
    let need_align = match buf.depth {
        AC_DEPTH_8 => 1,
        AC_DEPTH_16 => 2,
        _ => 4,
    };
    if !(buf.ptr as usize).is_multiple_of(need_align) {
        return Err(AcStatus::Misaligned);
    }
    Ok(BufferInfo {
        ptr: buf.ptr,
        width: buf.geom.width,
        height: buf.geom.height,
        row_bytes: buf.geom.row_bytes,
        total: total as usize,
    })
}

/// Sources must not overlap the output (legacy iterate/PF_COPY both require
/// independent source and destination). Sources overlapping each other is the
/// same-time sharing case and is allowed.
fn check_no_alias(src: &BufferInfo, out: &BufferInfo) -> Result<(), AcStatus> {
    let s = src.ptr as usize;
    let e = s + src.row_bytes * src.height as usize;
    let o = out.ptr as usize;
    let oe = o + out.row_bytes * out.height as usize;
    if s < oe && o < e {
        return Err(AcStatus::Aliased);
    }
    Ok(())
}

/// Panic containment: never let a panic unwind across the FFI boundary, never
/// abort. Exposed for a failure-injection test of the containment itself.
pub(crate) fn contained(f: impl FnOnce() -> Result<(), AcStatus>) -> AcStatus {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => AcStatus::Ok,
        Ok(Err(e)) => e,
        Err(_) => AcStatus::Panic,
    }
}

#[cfg(test)]
mod containment_tests {
    use super::*;

    #[test]
    fn injected_panic_is_contained_as_status_panic() {
        // Failure injection for the panic-containment idiom itself: a panic
        // inside the dispatch closure must surface as AcStatus::Panic and
        // must never unwind out of `contained` (SUPERVISION.md 5.2).
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {})); // silence the injected panic
        let status = contained(|| panic!("injected panic for the FFI boundary test"));
        std::panic::set_hook(prev);
        assert_eq!(status, AcStatus::Panic);
    }

    #[test]
    fn contained_ok_and_error_paths() {
        assert_eq!(contained(|| Ok(())), AcStatus::Ok);
        assert_eq!(
            contained(|| Err(AcStatus::BufferTooSmall)),
            AcStatus::BufferTooSmall
        );
    }
}

fn core_status(e: render_core::CoreError) -> AcStatus {
    match e {
        render_core::CoreError::InvalidGeometry => AcStatus::InvalidGeometry,
        render_core::CoreError::BufferTooSmall => AcStatus::BufferTooSmall,
        render_core::CoreError::Overflow => AcStatus::Overflow,
    }
}

/// Compose one RGBDelay frame.
///
/// `err`, when non-null, always receives the same status as the return value.
///
/// # Safety
/// - `params` must be null or point to a valid `AcParams` for the whole call;
///   each non-null `params.*.buf` must point to a valid `AcBuffer`.
/// - `output` must be null or point to a valid `AcBuffer` whose `ptr` is valid
///   for `geom.row_bytes * geom.height` bytes (aligned per depth) for the
///   whole call; likewise every source buffer.
/// - Buffers must not be mutated concurrently from other threads.
/// - No source buffer may alias the output buffer. Sources may alias each other.
#[no_mangle]
pub unsafe extern "C" fn rgbdelay_render_frame(
    params: *const AcParams,
    output: *mut AcBuffer,
    err: *mut AcStatus,
) -> AcStatus {
    let set_err = |status: AcStatus| -> AcStatus {
        if !err.is_null() {
            // SAFETY: err is null or a valid AcStatus slot for this call.
            unsafe { *err = status };
        }
        status
    };

    if params.is_null() || output.is_null() {
        return set_err(AcStatus::NullArgument);
    }
    // SAFETY: params/output validated non-null by the checks above; the caller
    // guarantees the pointees are valid for the whole call.
    let params = unsafe { &*params };
    let out_buf = unsafe { &*output };

    if params.red.buf.is_null() || params.green.buf.is_null() || params.blue.buf.is_null() {
        return set_err(AcStatus::NullArgument);
    }
    // SAFETY: source buffers are non-null; caller guarantees validity.
    let r_buf = unsafe { &*params.red.buf };
    let g_buf = unsafe { &*params.green.buf };
    let b_buf = unsafe { &*params.blue.buf };

    let out_info = match unsafe { validate_buffer(out_buf) } {
        Ok(i) => i,
        Err(e) => return set_err(e),
    };
    let r_info = match unsafe { validate_buffer(r_buf) } {
        Ok(i) => i,
        Err(e) => return set_err(e),
    };
    let g_info = match unsafe { validate_buffer(g_buf) } {
        Ok(i) => i,
        Err(e) => return set_err(e),
    };
    let b_info = match unsafe { validate_buffer(b_buf) } {
        Ok(i) => i,
        Err(e) => return set_err(e),
    };

    // All planes must share one depth (the legacy Render dispatched on the
    // output world depth alone; mixed-depth worlds are not a thing the host
    // can produce within the contract).
    if out_buf.depth != r_buf.depth || out_buf.depth != g_buf.depth || out_buf.depth != b_buf.depth
    {
        return set_err(AcStatus::UnsupportedDepth);
    }
    if let Err(e) = check_no_alias(&r_info, &out_info)
        .and_then(|()| check_no_alias(&g_info, &out_info))
        .and_then(|()| check_no_alias(&b_info, &out_info))
    {
        return set_err(e);
    }

    // 32bpc is outside the legacy contract; 8/16 map onto the core depths.
    let depth = match render_core::depth_from_bpc(out_buf.depth) {
        Some(d) => d,
        None => return set_err(AcStatus::UnsupportedDepth),
    };

    let core_params = render_core::Params {
        red: render_core::SourceDesc {
            width: r_info.width as i32,
            height: r_info.height as i32,
            row_bytes: r_info.row_bytes,
            origin_x: params.red.origin_x,
            origin_y: params.red.origin_y,
        },
        green: render_core::SourceDesc {
            width: g_info.width as i32,
            height: g_info.height as i32,
            row_bytes: g_info.row_bytes,
            origin_x: params.green.origin_x,
            origin_y: params.green.origin_y,
        },
        blue: render_core::SourceDesc {
            width: b_info.width as i32,
            height: b_info.height as i32,
            row_bytes: b_info.row_bytes,
            origin_x: params.blue.origin_x,
            origin_y: params.blue.origin_y,
        },
        out: render_core::SourceDesc {
            width: out_info.width as i32,
            height: out_info.height as i32,
            row_bytes: out_info.row_bytes,
            origin_x: params.out_origin_x,
            origin_y: params.out_origin_y,
        },
        same_source: params.same_source != 0,
    };

    // SAFETY: every buffer's ptr is non-null, aligned and validated to cover
    // row_bytes * height bytes for the whole call; no source aliases the output.
    let status = contained(|| unsafe {
        let r = std::slice::from_raw_parts(r_info.ptr, r_info.total);
        let g = std::slice::from_raw_parts(g_info.ptr, g_info.total);
        let b = std::slice::from_raw_parts(b_info.ptr, b_info.total);
        let out = std::slice::from_raw_parts_mut(out_info.ptr, out_info.total);
        render_core::compose(depth, &core_params, r, g, b, out).map_err(core_status)
    });
    set_err(status)
}
