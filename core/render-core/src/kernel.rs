//! Pixel-composition kernel: faithful port of the legacy `RGBDelayIterateT`
//! family (RGBDelay.cpp lines 11-163, extracted verbatim in
//! ref/kernel/rgbdelay_kernel.inc). Golden tests pin byte-for-byte equality
//! against the unmodified legacy kernel, so any behavioral deviation here is
//! a test failure, not a review question.

use crate::params;

/// Pixel depth handled by the core. 32bpc is outside the legacy contract
/// (params::DEPTHS_BPC) and is rejected at the FFI boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// 8bpc BGRA, u8 x4, premultiplied.
    Bpp8,
    /// 16bpc BGRA, u16 x4 on the AE 0..32768 scale, premultiplied.
    Bpp16,
}

impl Depth {
    /// Bytes per pixel.
    #[inline]
    pub fn pixel_size(self) -> usize {
        match self {
            Depth::Bpp8 => 4,
            Depth::Bpp16 => 8,
        }
    }
}

/// Geometry + origin of one source plane or the output plane, as the host
/// layer sees it in a `PF_LayerDef` / output world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceDesc {
    pub width: i32,
    pub height: i32,
    /// Bytes per row, padding included. Must be >= width * pixel_size and,
    /// like the legacy `A_long rowbytes`, representable as a 32-bit signed int.
    pub row_bytes: usize,
    /// Plane origin in effect-local coordinates (PF_LayerDef::origin_x/y).
    pub origin_x: i32,
    pub origin_y: i32,
}

/// Composition parameters. The three sources are the layer images the host
/// resolved for the R/G/B reference times (possibly the identical buffer for
/// several channels - `same_source`).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub red: SourceDesc,
    pub green: SourceDesc,
    pub blue: SourceDesc,
    pub out: SourceDesc,
    /// True when the host resolved all three channels to the identical
    /// `PF_LayerDef` (legacy fast-path precondition `red_ld == green_ld &&
    /// red_ld == blue_ld`).
    pub same_source: bool,
}

/// Core-level failure kinds. The FFI layer maps these onto `AcStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreError {
    /// Zero (or negative) width/height in a plane.
    InvalidGeometry,
    /// A slice is shorter than row_bytes * height.
    BufferTooSmall,
    /// A row_bytes or size multiplication exceeds the legacy A_long range.
    Overflow,
}

struct PlaneView {
    width: i32,
    height: i32,
    /// Bytes per row, guaranteed to fit in i32 (validated).
    row_bytes: i32,
    /// Output origin - source origin (legacy safe_sub result).
    off_x: i32,
    off_y: i32,
    /// Legacy compute_fast_flag result (bounds-check elision flag).
    fast: bool,
}

fn validate_plane(desc: &SourceDesc, px: usize, len: usize) -> Result<PlaneView, CoreError> {
    if desc.width <= 0 || desc.height <= 0 {
        return Err(CoreError::InvalidGeometry);
    }
    // Legacy rowbytes is A_long (32-bit); keep kernel arithmetic identical.
    if desc.row_bytes > i32::MAX as usize {
        return Err(CoreError::Overflow);
    }
    let min_row = desc
        .width
        .checked_mul(px as i32)
        .ok_or(CoreError::Overflow)? as usize;
    if desc.row_bytes < min_row {
        return Err(CoreError::BufferTooSmall);
    }
    let total = desc
        .row_bytes
        .checked_mul(desc.height as usize)
        .ok_or(CoreError::Overflow)?;
    if len < total {
        return Err(CoreError::BufferTooSmall);
    }
    Ok(PlaneView {
        width: desc.width,
        height: desc.height,
        row_bytes: desc.row_bytes as i32,
        off_x: 0,
        off_y: 0,
        fast: false,
    })
}

/// Port of the legacy `compute_fast_flag` (RGBDelay.cpp): true when the source
/// covers the output area completely, allowing the legacy kernel to elide the
/// per-pixel bounds check. Result-affecting behavior is identical to the
/// general path; the flag only preserves the legacy code shape.
fn compute_fast_flag(
    off_x: i32,
    off_y: i32,
    src_w: i32,
    src_h: i32,
    out_w: i32,
    out_h: i32,
) -> bool {
    if off_x > 0 || off_y > 0 {
        return false;
    }
    // Legacy overflow guard: `out_width - off_x` with off_x <= 0 adds |off_x|;
    // checked_sub covers the same overflow condition for both signs.
    let Some(required_width) = out_w.checked_sub(off_x) else {
        return false;
    };
    let Some(required_height) = out_h.checked_sub(off_y) else {
        return false;
    };
    src_w >= required_width && src_h >= required_height
}

/// Port of the legacy `get_channel_ptr`: byte offset of the source pixel for
/// output-local (x, y), or None when the sample is out of bounds (the legacy
/// kernel then uses the zero pixel).
///
/// Note: the legacy `x + off_x` is signed 32-bit arithmetic (UB on overflow in
/// C++, deterministic wrapping here); wrapping_add keeps the in-range results
/// bit-identical and makes the out-of-range case well-defined.
#[inline]
fn channel_offset(v: &PlaneView, x: i32, y: i32, px: usize) -> Option<usize> {
    if v.fast {
        if y < v.height && x < v.width {
            if y > 0 && v.row_bytes > i32::MAX / y {
                return None; // legacy overflow guard
            }
            return Some(y as usize * v.row_bytes as usize + x as usize * px);
        }
        return None;
    }
    let src_x = x.wrapping_add(v.off_x);
    let src_y = y.wrapping_add(v.off_y);
    if src_x >= 0 && src_x < v.width && src_y >= 0 && src_y < v.height {
        if src_y > 0 && v.row_bytes > i32::MAX / src_y {
            return None; // legacy overflow guard
        }
        return Some(src_y as usize * v.row_bytes as usize + src_x as usize * px);
    }
    None
}

/// Row-wise copy substitution for the legacy `PF_COPY(src, dst, nullptr,
/// nullptr)` (see ref/README.md): copies min(src, dst) pixel extents per row,
/// leaving stride padding untouched.
fn copy_layer(src: &[u8], src_v: &PlaneView, out: &mut [u8], out_v: &PlaneView, px: usize) {
    let w = src_v.width.min(out_v.width) as usize;
    let h = src_v.height.min(out_v.height) as usize;
    for y in 0..h {
        let s = y * src_v.row_bytes as usize;
        let d = y * out_v.row_bytes as usize;
        out[d..d + w * px].copy_from_slice(&src[s..s + w * px]);
    }
}

/// Compose one output frame from the R/G/B reference planes.
///
/// Equivalence with the legacy kernel (RGBDelayIterateT) is enforced by
/// tests/golden.rs against fixtures generated from the unmodified legacy code.
/// All buffers are plain slices: stride padding is preserved, aliasing between
/// the sources is allowed (same-time reference sharing), the sources must not
/// alias the output (the FFI layer rejects that).
pub fn compose(
    depth: Depth,
    p: &Params,
    red: &[u8],
    green: &[u8],
    blue: &[u8],
    out: &mut [u8],
) -> Result<(), CoreError> {
    let px = depth.pixel_size();

    let mut r = validate_plane(&p.red, px, red.len())?;
    let mut g = validate_plane(&p.green, px, green.len())?;
    let mut b = validate_plane(&p.blue, px, blue.len())?;
    let o = validate_plane(&p.out, px, out.len())?;

    // Legacy Render(): offsets via safe_sub; on overflow fall back to a copy
    // of the red source (existing quirk, preserved).
    let (r_ox, r_oy) = match (
        p.out.origin_x.checked_sub(p.red.origin_x),
        p.out.origin_y.checked_sub(p.red.origin_y),
    ) {
        (Some(x), Some(y)) => (x, y),
        _ => {
            copy_layer(red, &r, out, &o, px);
            return Ok(());
        }
    };
    let (g_ox, g_oy) = match (
        p.out.origin_x.checked_sub(p.green.origin_x),
        p.out.origin_y.checked_sub(p.green.origin_y),
    ) {
        (Some(x), Some(y)) => (x, y),
        _ => {
            copy_layer(red, &r, out, &o, px);
            return Ok(());
        }
    };
    let (b_ox, b_oy) = match (
        p.out.origin_x.checked_sub(p.blue.origin_x),
        p.out.origin_y.checked_sub(p.blue.origin_y),
    ) {
        (Some(x), Some(y)) => (x, y),
        _ => {
            copy_layer(red, &r, out, &o, px);
            return Ok(());
        }
    };

    r.off_x = r_ox;
    r.off_y = r_oy;
    r.fast = compute_fast_flag(r_ox, r_oy, r.width, r.height, o.width, o.height);
    g.off_x = g_ox;
    g.off_y = g_oy;
    g.fast = compute_fast_flag(g_ox, g_oy, g.width, g.height, o.width, o.height);
    b.off_x = b_ox;
    b.off_y = b_oy;
    b.fast = compute_fast_flag(b_ox, b_oy, b.width, b.height, o.width, o.height);

    // Legacy fast path: identical layer for all channels, zero offsets,
    // matching size -> PF_COPY of the red source.
    if p.same_source && r_ox == 0 && r_oy == 0 && r.width == o.width && r.height == o.height {
        copy_layer(red, &r, out, &o, px);
        return Ok(());
    }

    match depth {
        Depth::Bpp8 => compose8(&r, &g, &b, &o, red, green, blue, out),
        Depth::Bpp16 => compose16(&r, &g, &b, &o, red, green, blue, out),
    }
    Ok(())
}

/// Per-pixel composition, 8bpc. Memory layout per pixel: [alpha, red, green,
/// blue] (u8 x4, premultiplied). Out-of-bounds samples read as the zero pixel
/// (0,0,0,0). Alpha is the **max** across the three channels (legacy comment
/// preserved: max, not sum, keeps transparent areas transparent).
#[allow(clippy::too_many_arguments)] // mirrors the legacy kernel's per-channel decomposition
fn compose8(
    r: &PlaneView,
    g: &PlaneView,
    b: &PlaneView,
    o: &PlaneView,
    rs: &[u8],
    gs: &[u8],
    bs: &[u8],
    out: &mut [u8],
) {
    let px = 4usize;
    for y in 0..o.height {
        let out_row = y as usize * o.row_bytes as usize;
        for x in 0..o.width {
            // [alpha, red, green, blue]; missing channel -> zero pixel
            let rpx = channel_offset(r, x, y, px)
                .map(|off| [rs[off], rs[off + 1], rs[off + 2], rs[off + 3]])
                .unwrap_or([0, 0, 0, 0]);
            let gpx = channel_offset(g, x, y, px)
                .map(|off| [gs[off], gs[off + 1], gs[off + 2], gs[off + 3]])
                .unwrap_or([0, 0, 0, 0]);
            let bpx = channel_offset(b, x, y, px)
                .map(|off| [bs[off], bs[off + 1], bs[off + 2], bs[off + 3]])
                .unwrap_or([0, 0, 0, 0]);
            let d = out_row + x as usize * px;
            let alpha = rpx[0].max(gpx[0]).max(bpx[0]);
            out[d] = alpha;
            out[d + 1] = rpx[1]; // red from the red-time sample
            out[d + 2] = gpx[2]; // green from the green-time sample
            out[d + 3] = bpx[3]; // blue from the blue-time sample
        }
    }
}

/// Per-pixel composition, 16bpc. Per pixel: [alpha, red, green, blue] as
/// native-endian u16 x4 on the AE 0..32768 scale (premultiplied).
#[allow(clippy::too_many_arguments)] // mirrors the legacy kernel's per-channel decomposition
fn compose16(
    r: &PlaneView,
    g: &PlaneView,
    b: &PlaneView,
    o: &PlaneView,
    rs: &[u8],
    gs: &[u8],
    bs: &[u8],
    out: &mut [u8],
) {
    let px = 8usize;
    #[inline]
    fn ch(s: &[u8], off: usize, i: usize) -> u16 {
        u16::from_ne_bytes([s[off + i * 2], s[off + i * 2 + 1]])
    }
    for y in 0..o.height {
        let out_row = y as usize * o.row_bytes as usize;
        for x in 0..o.width {
            let rpx = channel_offset(r, x, y, px)
                .map(|off| {
                    [
                        ch(rs, off, 0),
                        ch(rs, off, 1),
                        ch(rs, off, 2),
                        ch(rs, off, 3),
                    ]
                })
                .unwrap_or([0, 0, 0, 0]);
            let gpx = channel_offset(g, x, y, px)
                .map(|off| {
                    [
                        ch(gs, off, 0),
                        ch(gs, off, 1),
                        ch(gs, off, 2),
                        ch(gs, off, 3),
                    ]
                })
                .unwrap_or([0, 0, 0, 0]);
            let bpx = channel_offset(b, x, y, px)
                .map(|off| {
                    [
                        ch(bs, off, 0),
                        ch(bs, off, 1),
                        ch(bs, off, 2),
                        ch(bs, off, 3),
                    ]
                })
                .unwrap_or([0, 0, 0, 0]);
            let alpha = rpx[0].max(gpx[0]).max(bpx[0]);
            let d = out_row + x as usize * px;
            out[d..d + 2].copy_from_slice(&alpha.to_ne_bytes());
            out[d + 2..d + 4].copy_from_slice(&rpx[1].to_ne_bytes());
            out[d + 4..d + 6].copy_from_slice(&gpx[2].to_ne_bytes());
            out[d + 6..d + 8].copy_from_slice(&bpx[3].to_ne_bytes());
        }
    }
}

/// Depth supported by the core, by bits per channel (params::DEPTHS_BPC).
pub fn depth_from_bpc(bpc: u8) -> Option<Depth> {
    match bpc {
        8 => Some(Depth::Bpp8),
        16 => Some(Depth::Bpp16),
        _ => None,
    }
}

// Re-export contract constants for host-side parity checks.
pub use params::DEPTHS_BPC;
