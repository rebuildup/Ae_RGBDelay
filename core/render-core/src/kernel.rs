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
    /// 8bpc, logical 4-channel premultiplied. Physical memory order is
    /// AE-native PF_Pixel {alpha, red, green, blue} (u8 x4, NO swizzle).
    Bpp8,
    /// 16bpc, logical 4-channel premultiplied. Physical memory order is
    /// AE-native PF_Pixel16 {alpha, red, green, blue} (u16 x4, AE 0..32768
    /// scale, NO swizzle).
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
        Depth::Bpp8 => compose_px::<Px8>(&r, &g, &b, &o, red, green, blue, out),
        Depth::Bpp16 => compose_px::<Px16>(&r, &g, &b, &o, red, green, blue, out),
    }
    Ok(())
}

/// Sampling window of one source within the output area: output pixels
/// (x, y) with x0 <= x < x1 and y0 <= y < y1 sample this source; every other
/// pixel reads the zero pixel. Equivalent to the legacy `get_channel_ptr`
/// bounds check: the legacy code guarded its offset arithmetic explicitly
/// (`safe_sub` for the origin differences, `LONG_MAX / y` for the row
/// multiply), and this i64 window form yields the identical in-bounds set
/// without needing per-operation guards; computed once per plane instead of
/// per pixel so the inner loops run without bounds branches.
struct Window {
    x0: i64,
    x1: i64,
    y0: i64,
    y1: i64,
}

fn window(v: &PlaneView, out_w: i32, out_h: i32) -> Window {
    let off_x = v.off_x as i64;
    let off_y = v.off_y as i64;
    Window {
        x0: (-off_x).max(0),
        x1: (out_w as i64).min(v.width as i64 - off_x),
        y0: (-off_y).max(0),
        y1: (out_h as i64).min(v.height as i64 - off_y),
    }
}

/// Per-pixel component access for one depth.
trait Px {
    const SIZE: usize;
    /// [alpha, red, green, blue] of one pixel, zero-extended to u16.
    fn read(p: &[u8]) -> [u16; 4];
    /// Writes one composed pixel (max alpha, per-channel RGB).
    fn write(out: &mut [u8], alpha: u16, r: u16, g: u16, b: u16);
}

struct Px8;
impl Px for Px8 {
    const SIZE: usize = 4;
    #[inline]
    fn read(p: &[u8]) -> [u16; 4] {
        // Fixed-size arrays: no bounds checks in the hot loop.
        let p: &[u8; 4] = p.try_into().unwrap();
        [p[0] as u16, p[1] as u16, p[2] as u16, p[3] as u16]
    }
    #[inline]
    fn write(out: &mut [u8], alpha: u16, r: u16, g: u16, b: u16) {
        let o: &mut [u8; 4] = out.try_into().unwrap();
        o[0] = alpha as u8;
        o[1] = r as u8;
        o[2] = g as u8;
        o[3] = b as u8;
    }
}

struct Px16;
impl Px for Px16 {
    const SIZE: usize = 8;
    #[inline]
    fn read(p: &[u8]) -> [u16; 4] {
        let p: &[u8; 8] = p.try_into().unwrap();
        [
            u16::from_ne_bytes([p[0], p[1]]),
            u16::from_ne_bytes([p[2], p[3]]),
            u16::from_ne_bytes([p[4], p[5]]),
            u16::from_ne_bytes([p[6], p[7]]),
        ]
    }
    #[inline]
    fn write(out: &mut [u8], alpha: u16, r: u16, g: u16, b: u16) {
        // Fixed-size array + per-byte stores keep the hot loop branch-free
        // while staying native-endian correct.
        let o: &mut [u8; 8] = out.try_into().unwrap();
        let ab = alpha.to_ne_bytes();
        let rb = r.to_ne_bytes();
        let gb = g.to_ne_bytes();
        let bb = b.to_ne_bytes();
        o[0] = ab[0];
        o[1] = ab[1];
        o[2] = rb[0];
        o[3] = rb[1];
        o[4] = gb[0];
        o[5] = gb[1];
        o[6] = bb[0];
        o[7] = bb[1];
    }
}

/// Per-pixel composition for one depth, row-segmented.
///
/// For each output row, the three sources' valid x ranges are [x0, x1)
/// intervals; they partition the row into at most 7 segments with a constant
/// in/out-of-bounds pattern per channel. Within a segment every channel
/// either streams from a contiguous source slice or contributes the zero
/// pixel, so the inner loop has no per-pixel bounds checks. Semantics are
/// identical to the legacy kernel (zero pixel out of bounds, per-channel RGB,
/// max alpha); tests/golden.rs pins byte-for-byte equality and
/// tests/props.rs pins the boundary conditions.
#[allow(clippy::too_many_arguments)] // mirrors the legacy kernel's per-channel decomposition
fn compose_px<P: Px>(
    r: &PlaneView,
    g: &PlaneView,
    b: &PlaneView,
    o: &PlaneView,
    rs: &[u8],
    gs: &[u8],
    bs: &[u8],
    out: &mut [u8],
) {
    let px = P::SIZE;
    let out_w = o.width as i64;
    let out_h = o.height as i64;

    let rw = window(r, o.width, o.height);
    let gw = window(g, o.width, o.height);
    let bw = window(b, o.width, o.height);

    let zero_pixel = vec![0u8; px];
    for y in 0..out_h {
        let row = y * o.row_bytes as i64;
        let out_row = &mut out[row as usize..(row + out_w * px as i64) as usize];

        let r_active = rw.x0 < rw.x1 && rw.y0 <= y && y < rw.y1;
        let g_active = gw.x0 < gw.x1 && gw.y0 <= y && y < gw.y1;
        let b_active = bw.x0 < bw.x1 && bw.y0 <= y && y < bw.y1;

        // Segment boundaries: the union of the active channels' [x0, x1)
        // edges within (0, out_w). Every segment then lies entirely inside
        // or outside each window, so per-pixel bounds checks vanish.
        let mut edges: Vec<i64> = vec![0, out_w];
        for (active, w) in [(r_active, &rw), (g_active, &gw), (b_active, &bw)] {
            if active {
                for e in [w.x0, w.x1] {
                    if e > 0 && e < out_w {
                        edges.push(e);
                    }
                }
            }
        }
        edges.sort_unstable();
        edges.dedup();

        for w in 0..edges.len().saturating_sub(1) {
            let (s, e) = (edges[w], edges[w + 1]);
            if s == e {
                continue;
            }
            // Row-active AND x-window covers the whole segment (segments
            // are built from the window edges, so coverage is all-or-none).
            let rseg = if r_active && rw.x0 <= s && e <= rw.x1 {
                Some(source_seg(rs, r, y, s, e, px as i64))
            } else {
                None
            };
            let gseg = if g_active && gw.x0 <= s && e <= gw.x1 {
                Some(source_seg(gs, g, y, s, e, px as i64))
            } else {
                None
            };
            let bseg = if b_active && bw.x0 <= s && e <= bw.x1 {
                Some(source_seg(bs, b, y, s, e, px as i64))
            } else {
                None
            };

            let out_seg = &mut out_row[(s * px as i64) as usize..(e * px as i64) as usize];
            let rit = match rseg {
                Some(seg) => Either::A(seg.chunks_exact(px)),
                None => Either::B(std::iter::repeat(zero_pixel.as_slice())),
            };
            let git = match gseg {
                Some(seg) => Either::A(seg.chunks_exact(px)),
                None => Either::B(std::iter::repeat(zero_pixel.as_slice())),
            };
            let bit = match bseg {
                Some(seg) => Either::A(seg.chunks_exact(px)),
                None => Either::B(std::iter::repeat(zero_pixel.as_slice())),
            };

            for (((rv, gv), bv), ov) in rit.zip(git).zip(bit).zip(out_seg.chunks_exact_mut(px)) {
                let rp = P::read(rv);
                let gp = P::read(gv);
                let bp = P::read(bv);
                let alpha = rp[0].max(gp[0]).max(bp[0]);
                P::write(ov, alpha, rp[1], gp[2], bp[3]);
            }
        }
    }
}

/// Contiguous source bytes for output x in [s, e) on row y (caller guarantees
/// the window covers the segment; SAFETY-free: bounds follow from validate +
/// window math).
fn source_seg<'a>(src: &'a [u8], v: &'a PlaneView, y: i64, s: i64, e: i64, px: i64) -> &'a [u8] {
    let row_off = (y + v.off_y as i64) * v.row_bytes as i64;
    let start = row_off + (s + v.off_x as i64) * px;
    let end = row_off + (e + v.off_x as i64) * px;
    &src[start as usize..end as usize]
}

/// Small either-type for segment pixel streams (active source chunks vs the
/// infinite zero-pixel stream).
enum Either<A, B> {
    A(A),
    B(B),
}

impl<A, B> Iterator for Either<A, B>
where
    A: Iterator,
    B: Iterator<Item = A::Item>,
{
    type Item = A::Item;
    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Either::A(a) => a.next(),
            Either::B(b) => b.next(),
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Either::A(a) => a.size_hint(),
            Either::B(_) => (0, None),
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
