// RGBDelay reference harness (Issue #4).
//
// Purpose:
//  1. Compile the legacy pixel-composition kernel verbatim
//     (ref/kernel/rgbdelay_kernel.inc) against minimal AE stubs
//     (ref/ae_stub/ae_stub.h).
//  2. Drive it with deterministic fixed inputs covering the product-specific
//     conditions (zero delay / same-time sharing / 3 distinct times /
//     out-of-bounds sampling / padded strides / transparency /
//     counterexamples) at depths 8 and 16, and dump expected raw buffers +
//     manifest.json into verify/golden/cases/ ("make -C ref golden").
//  3. Expose rgbdelay_ref_compose() (C ABI) so criterion benches can time the
//     reference kernel against the Rust core on identical inputs.
//
// Substituted AE surfaces (each substitution is also listed in ref/README.md):
//  - PF_iterate8Suite1()/PF_iterate16Suite1() iterate loop:
//      replaced by a plain per-pixel loop over the output area with the same
//      (x, y) local coordinates and the same per-pixel callback.
//  - PF_COPY(layer, output, nullptr, nullptr):
//      replaced by a row-wise copy of min(source, output) pixel extents.
//  - safe_sub overflow fallback (PF_COPY of the red source): same substitution.
//  - PF_CHECKOUT_PARAM/PF_CHECKIN_PARAM, safe_time_calc, AEFX_CLR_STRUCT, ERR:
//      host-layer responsibilities; the harness receives already-resolved
//      source buffers (the golden cases encode the resolution results).

#include "../ae_stub/ae_stub.h"

#include <cstdio>
#include <cstring>
#include <cstdint>
#include <cstdlib>
#include <fstream>
#include <string>
#include <vector>

#include "../kernel/rgbdelay_kernel.inc"

// ---------------------------------------------------------------------------
// Deterministic PRNG (splitmix64) - fixed seeds only; no time or random device.

static uint64_t splitmix64(uint64_t* state) {
    uint64_t z = (*state += 0x9E3779B97F4A7C15ULL);
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
    return z ^ (z >> 31);
}

// ---------------------------------------------------------------------------
// Buffer view: raw plane with geometry (no ownership).

struct Plane {
    uint8_t* data = nullptr;
    int32_t width = 0, height = 0;
    int64_t row_bytes = 0;
    int32_t origin_x = 0, origin_y = 0;
    const char* base() const { return reinterpret_cast<const char*>(data); }
    size_t total() const { return static_cast<size_t>(row_bytes) * static_cast<size_t>(height); }
};

enum RefDepth { REF_DEPTH8 = 8, REF_DEPTH16 = 16 };

static const uint8_t kPaddingByte = 0xCC;

// Fill a plane with a deterministic, channel-discriminating pattern.
// channel 0=R, 1=G, 2=B, -1=neutral (shared buffers). Patterns include a
// sparse alpha lattice with explicit fully-transparent (0) and fully-opaque
// (255 / 32768) pixels so that max-alpha composition is observable.
static void fill_pattern(uint8_t* data, int32_t width, int32_t height, int64_t row_bytes,
                         int depth, int channel, uint64_t seed) {
    for (int64_t i = 0; i < static_cast<int64_t>(row_bytes) * height; i++) {
        data[i] = kPaddingByte;
    }
    uint64_t state = seed * 0x1000193ULL + 0x9E37ULL;
    for (int32_t y = 0; y < height; y++) {
        uint8_t* row = data + static_cast<size_t>(y) * row_bytes;
        for (int32_t x = 0; x < width; x++) {
            uint64_t r = splitmix64(&state);
            if (depth == REF_DEPTH8) {
                PF_Pixel* p = reinterpret_cast<PF_Pixel*>(row) + x;
                p->red = static_cast<uint8_t>((r >> 0) & 0xFF);
                p->green = static_cast<uint8_t>((r >> 8) & 0xFF);
                p->blue = static_cast<uint8_t>((r >> 16) & 0xFF);
                if ((x % 7 == 3 && y % 5 == 1) || (x == 0 && y == 0)) {
                    p->alpha = 0;
                } else if (x % 7 == 5 && y % 5 == 2) {
                    p->alpha = 255;
                } else {
                    p->alpha = static_cast<uint8_t>((r >> 24) & 0xFF);
                }
                if (channel >= 0) {
                    (&p->red)[channel] = 0xF0;  // channel-dominant bias
                }
            } else {
                PF_Pixel16* p = reinterpret_cast<PF_Pixel16*>(row) + x;
                p->red = static_cast<uint16_t>((r >> 0) & 0x7FFF);
                p->green = static_cast<uint16_t>((r >> 8) & 0x7FFF);
                p->blue = static_cast<uint16_t>((r >> 16) & 0x7FFF);
                if ((x % 7 == 3 && y % 5 == 1) || (x == 0 && y == 0)) {
                    p->alpha = 0;
                } else if (x % 7 == 5 && y % 5 == 2) {
                    p->alpha = 32768;  // AE 16bpc maximum
                } else {
                    p->alpha = static_cast<uint16_t>((r >> 24) & 0x7FFF);
                }
                if (channel >= 0) {
                    (&p->red)[channel] = 0x7000;
                }
            }
        }
    }
}

// Row-wise copy substitution for PF_COPY(src, dst, nullptr, nullptr):
// copies min(src, dst) pixel extents row by row (matches the legacy fast path
// where extents are equal by precondition, and the overflow fallback).
static void copy_layer(const Plane& src, const Plane& dst, int depth) {
    const size_t bpp = (depth == REF_DEPTH8) ? 4 : 8;
    const int32_t w = (src.width < dst.width) ? src.width : dst.width;
    const int32_t h = (src.height < dst.height) ? src.height : dst.height;
    for (int32_t y = 0; y < h; y++) {
        std::memcpy(dst.data + static_cast<size_t>(y) * dst.row_bytes,
                    src.data + static_cast<size_t>(y) * src.row_bytes,
                    static_cast<size_t>(w) * bpp);
    }
}

// ---------------------------------------------------------------------------
// Reference composition: replicates the legacy Render() kernel-driving
// section (refcon assembly, safe_sub offsets with overflow fallback,
// compute_fast_flag, same-source PF_COPY fast path, iterate-suite loop).
// Returns 0 on success.

static int32_t compose_ptr(int depth,
                           const Plane& r, const Plane& g, const Plane& b,
                           Plane& out, bool same_source) {
    if (depth != REF_DEPTH8 && depth != REF_DEPTH16) return -1;

    RGBDelayIterateRefcon rc{};
    rc.r_base = r.base(); rc.r_rowbytes = static_cast<A_long>(r.row_bytes); rc.r_width = r.width; rc.r_height = r.height;
    rc.g_base = g.base(); rc.g_rowbytes = static_cast<A_long>(g.row_bytes); rc.g_width = g.width; rc.g_height = g.height;
    rc.b_base = b.base(); rc.b_rowbytes = static_cast<A_long>(b.row_bytes); rc.b_width = b.width; rc.b_height = b.height;

    // Legacy: offsets via safe_sub; on overflow fall back to PF_COPY(red).
    if (!safe_sub(out.origin_x, r.origin_x, &rc.r_off_x) ||
        !safe_sub(out.origin_y, r.origin_y, &rc.r_off_y) ||
        !safe_sub(out.origin_x, g.origin_x, &rc.g_off_x) ||
        !safe_sub(out.origin_y, g.origin_y, &rc.g_off_y) ||
        !safe_sub(out.origin_x, b.origin_x, &rc.b_off_x) ||
        !safe_sub(out.origin_y, b.origin_y, &rc.b_off_y)) {
        copy_layer(r, out, depth);
        return 0;
    }

    rc.r_fast = compute_fast_flag(rc.r_off_x, rc.r_off_y, rc.r_width, rc.r_height, out.width, out.height);
    rc.g_fast = compute_fast_flag(rc.g_off_x, rc.g_off_y, rc.g_width, rc.g_height, out.width, out.height);
    rc.b_fast = compute_fast_flag(rc.b_off_x, rc.b_off_y, rc.b_width, rc.b_height, out.width, out.height);

    // Legacy fast path: identical layer for all channels, zero offset, size match.
    if (same_source && rc.r_off_x == 0 && rc.r_off_y == 0 &&
        rc.r_width == out.width && rc.r_height == out.height) {
        copy_layer(r, out, depth);
        return 0;
    }

    // Iterate-suite substitution: per-pixel loop over the output area.
    if (depth == REF_DEPTH8) {
        for (A_long y = 0; y < out.height; y++) {
            PF_Pixel* out_row = reinterpret_cast<PF_Pixel*>(
                out.data + static_cast<size_t>(y) * out.row_bytes);
            for (A_long x = 0; x < out.width; x++) {
                RGBDelayIterate8(&rc, x, y, nullptr, out_row + x);
            }
        }
    } else {
        for (A_long y = 0; y < out.height; y++) {
            PF_Pixel16* out_row = reinterpret_cast<PF_Pixel16*>(
                out.data + static_cast<size_t>(y) * out.row_bytes);
            for (A_long x = 0; x < out.width; x++) {
                RGBDelayIterate16(&rc, x, y, nullptr, out_row + x);
            }
        }
    }
    return 0;
}

// C ABI for benches (criterion via the cc crate): identical composition path.
extern "C" int32_t rgbdelay_ref_compose(
    int32_t depth,
    const uint8_t* r_data, int32_t r_w, int32_t r_h, int64_t r_rb, int32_t r_ox, int32_t r_oy,
    const uint8_t* g_data, int32_t g_w, int32_t g_h, int64_t g_rb, int32_t g_ox, int32_t g_oy,
    const uint8_t* b_data, int32_t b_w, int32_t b_h, int64_t b_rb, int32_t b_ox, int32_t b_oy,
    uint8_t* out_data, int32_t out_w, int32_t out_h, int64_t out_rb, int32_t out_ox, int32_t out_oy,
    int32_t same_source) {
    if (depth != 8 && depth != 16) return -1;
    if (r_rb > INT32_MAX || g_rb > INT32_MAX || b_rb > INT32_MAX || out_rb > INT32_MAX) return -2;
    Plane r{const_cast<uint8_t*>(r_data), r_w, r_h, r_rb, r_ox, r_oy};
    Plane g{const_cast<uint8_t*>(g_data), g_w, g_h, g_rb, g_ox, g_oy};
    Plane b{const_cast<uint8_t*>(b_data), b_w, b_h, b_rb, b_ox, b_oy};
    Plane out{out_data, out_w, out_h, out_rb, out_ox, out_oy};
    return compose_ptr(depth, r, g, b, out, same_source != 0);
}

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4) for golden manifests.

namespace refsha {

struct Sha256 {
    uint32_t h[8];
    uint64_t len = 0;
    uint8_t buf[64];
    size_t buflen = 0;
};

static const uint32_t K[64] = {
    0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
    0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
    0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
    0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
    0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
    0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
    0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
    0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2};

static inline uint32_t rotr(uint32_t x, int n) { return (x >> n) | (x << (32 - n)); }

static void init(Sha256* s) {
    s->h[0]=0x6a09e667; s->h[1]=0xbb67ae85; s->h[2]=0x3c6ef372; s->h[3]=0xa54ff53a;
    s->h[4]=0x510e527f; s->h[5]=0x9b05688c; s->h[6]=0x1f83d9ab; s->h[7]=0x5be0cd19;
    s->len = 0; s->buflen = 0;
}

static void block(Sha256* s, const uint8_t* p) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = (uint32_t)p[i*4] << 24 | (uint32_t)p[i*4+1] << 16 |
               (uint32_t)p[i*4+2] << 8 | (uint32_t)p[i*4+3];
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr(w[i-15],7) ^ rotr(w[i-15],18) ^ (w[i-15] >> 3);
        uint32_t s1 = rotr(w[i-2],17) ^ rotr(w[i-2],19) ^ (w[i-2] >> 10);
        w[i] = w[i-16] + s0 + w[i-7] + s1;
    }
    uint32_t a=s->h[0],b=s->h[1],c=s->h[2],d=s->h[3],e=s->h[4],f=s->h[5],gg=s->h[6],h=s->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = rotr(e,6) ^ rotr(e,11) ^ rotr(e,25);
        uint32_t ch = (e & f) ^ (~e & gg);
        uint32_t t1 = h + S1 + ch + K[i] + w[i];
        uint32_t S0 = rotr(a,2) ^ rotr(a,13) ^ rotr(a,22);
        uint32_t mj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = S0 + mj;
        h=gg; gg=f; f=e; e=d+t1; d=c; c=b; b=a; a=t1+t2;
    }
    s->h[0]+=a; s->h[1]+=b; s->h[2]+=c; s->h[3]+=d;
    s->h[4]+=e; s->h[5]+=f; s->h[6]+=gg; s->h[7]+=h;
}

static void update(Sha256* s, const uint8_t* data, size_t n) {
    s->len += n;
    while (n > 0) {
        size_t take = 64 - s->buflen;
        if (take > n) take = n;
        std::memcpy(s->buf + s->buflen, data, take);
        s->buflen += take; data += take; n -= take;
        if (s->buflen == 64) { block(s, s->buf); s->buflen = 0; }
    }
}

static std::string hex(Sha256* s) {
    uint8_t tail[72];
    size_t n = s->buflen;
    std::memcpy(tail, s->buf, n);
    tail[n++] = 0x80;
    size_t padto = (n <= 56) ? 64 : 128;
    std::memset(tail + n, 0, padto - n);
    uint64_t bits = s->len * 8;
    for (int i = 0; i < 8; i++) tail[padto - 1 - i] = (uint8_t)(bits >> (8 * i));
    block(s, tail);
    if (padto == 128) block(s, tail + 64);
    char out[65];
    for (int i = 0; i < 8; i++) {
        std::snprintf(out + i * 8, 9, "%08x", s->h[i]);
    }
    out[64] = '\0';
    return std::string(out, 64);
}

static std::string file(const char* path) {
    std::ifstream f(path, std::ios::binary);
    Sha256 s; init(&s);
    char buf[8192];
    while (f.read(buf, sizeof(buf)) || f.gcount() > 0) {
        update(&s, reinterpret_cast<uint8_t*>(buf), static_cast<size_t>(f.gcount()));
        if (f.gcount() < static_cast<std::streamsize>(sizeof(buf))) break;
    }
    return hex(&s);
}

}  // namespace refsha

// ---------------------------------------------------------------------------
// Golden case generation.

struct SrcSpec {
    int32_t w, h, pad, ox, oy;
};

struct CaseSpec {
    const char* name;
    const char* condition;
    SrcSpec out, r, g, b;
    int share;   // 0: distinct buffers, 1: R==G shared, 2: all three shared
    uint64_t seed_r, seed_g, seed_b;
};

// Product-issue conditions mapped to source-resolution results:
//  - 遅延ゼロ / 同時刻 / 3時刻  -> buffer identity (share) between channels
//  - 先頭末尾 / 範囲外 -> spatial out-of-bounds sampling (zero pixel) via
//    differing origins/sizes; time clamping itself is host-side (safe_time_calc)
//  - 途中取得失敗 -> host aborts before composition; encoded in the
//    ae-a8n/aexlo verification docs, not in the core golden set.
static const CaseSpec kCases[] = {
    {"zero_delay_same_time",
     "all delays zero: every channel resolves to the current-time input layer (single shared buffer; legacy PF_COPY fast path)",
     {24, 16, 8, 0, 0},
     {24, 16, 8, 0, 0}, {24, 16, 8, 0, 0}, {24, 16, 8, 0, 0},
     2, 1001, 1002, 1003},
    {"same_time_partial_share",
     "R and G delays resolve to the same time (shared checkout), B samples a different time",
     {24, 16, 8, 0, 0},
     {24, 16, 8, 0, 0}, {24, 16, 8, 0, 0}, {24, 16, 12, 0, 0},
     1, 2001, 2002, 2003},
    {"three_times_distinct",
     "three distinct reference times: three distinct buffers, same geometry, no offsets",
     {24, 16, 8, 0, 0},
     {24, 16, 8, 0, 0}, {24, 16, 12, 0, 0}, {24, 16, 16, 0, 0},
     0, 3001, 3002, 3003},
    {"offsets_out_of_bounds",
     "reference layers with shifted origins and smaller extents: partial coverage, out-of-bounds zero pixels",
     {24, 16, 8, 0, 0},
     {16, 10, 8, -4, -2}, {20, 14, 12, 0, 0}, {24, 16, 16, 5, 3},
     0, 4001, 4002, 4003},
    {"stride_padding_alpha",
     "padded strides on every buffer plus alpha lattice (0 / 255 / 32768) exercising max-alpha composition",
     {24, 16, 16, 0, 0},
     {24, 16, 24, 0, 0}, {24, 16, 32, 0, 0}, {24, 16, 40, 0, 0},
     0, 5001, 5002, 5003},
    {"counterexample_channels",
     "channel-dominant patterns with distinct origins/sizes: detects channel swaps, alpha-sum errors and bounds off-by-ones",
     {32, 20, 8, 10, 7},
     {20, 12, 8, 0, 0}, {26, 16, 12, 6, 4}, {32, 20, 16, 14, 11},
     0, 6001, 6002, 6003},
};

static void write_file(const std::string& path, const void* data, size_t n) {
    std::ofstream f(path, std::ios::binary);
    f.write(reinterpret_cast<const char*>(data), static_cast<std::streamsize>(n));
}

static size_t plane_bytes(int32_t w, int32_t h, int32_t pad, int depth) {
    const int64_t rb = static_cast<int64_t>(w) * ((depth == 8) ? 4 : 8) + pad;
    return static_cast<size_t>(rb) * static_cast<size_t>(h);
}

static int generate_golden(const char* out_root) {
    const char* baseline = "428212af2793f27e65af5fab483c55a396c7b7ba";
    int failures = 0;
    for (const CaseSpec& cs : kCases) {
        for (int depth : {8, 16}) {
            const int bpp = (depth == 8) ? 4 : 8;
            std::vector<uint8_t> rbuf(plane_bytes(cs.r.w, cs.r.h, cs.r.pad, depth));
            std::vector<uint8_t> gbuf(plane_bytes(cs.g.w, cs.g.h, cs.g.pad, depth));
            std::vector<uint8_t> bbuf(plane_bytes(cs.b.w, cs.b.h, cs.b.pad, depth));
            std::vector<uint8_t> outbuf(plane_bytes(cs.out.w, cs.out.h, cs.out.pad, depth));
            std::vector<uint8_t> outbuf2(plane_bytes(cs.out.w, cs.out.h, cs.out.pad, depth));

            fill_pattern(rbuf.data(), cs.r.w, cs.r.h, static_cast<int64_t>(cs.r.w) * bpp + cs.r.pad,
                         depth, (cs.share >= 1) ? -1 : 0, cs.seed_r);
            if (cs.share == 0) {
                fill_pattern(gbuf.data(), cs.g.w, cs.g.h, static_cast<int64_t>(cs.g.w) * bpp + cs.g.pad,
                             depth, 1, cs.seed_g);
                fill_pattern(bbuf.data(), cs.b.w, cs.b.h, static_cast<int64_t>(cs.b.w) * bpp + cs.b.pad,
                             depth, 2, cs.seed_b);
            } else if (cs.share == 1) {
                fill_pattern(bbuf.data(), cs.b.w, cs.b.h, static_cast<int64_t>(cs.b.w) * bpp + cs.b.pad,
                             depth, 2, cs.seed_b);
            }
            // share>=1: the host resolved R (and, for share==2, G too) to the
            // same layer as R; those channels alias the R buffer exactly like
            // the host aliases the input layer / a shared PF_CHECKOUT_PARAM.

            Plane r{rbuf.data(), cs.r.w, cs.r.h, static_cast<int64_t>(cs.r.w) * bpp + cs.r.pad, cs.r.ox, cs.r.oy};
            Plane g{gbuf.data(), cs.g.w, cs.g.h, static_cast<int64_t>(cs.g.w) * bpp + cs.g.pad, cs.g.ox, cs.g.oy};
            Plane b{bbuf.data(), cs.b.w, cs.b.h, static_cast<int64_t>(cs.b.w) * bpp + cs.b.pad, cs.b.ox, cs.b.oy};
            Plane out{outbuf.data(), cs.out.w, cs.out.h, static_cast<int64_t>(cs.out.w) * bpp + cs.out.pad, cs.out.ox, cs.out.oy};
            Plane out2{outbuf2.data(), cs.out.w, cs.out.h, static_cast<int64_t>(cs.out.w) * bpp + cs.out.pad, cs.out.ox, cs.out.oy};

            const bool same_source =
                (cs.share == 2) ||
                (cs.share == 1 && rbuf.data() == gbuf.data());
            // share==1 means the R and G planes alias one buffer; emulate by
            // pointing G at the R buffer (identical data, identical pointer,
            // as the host does with a shared PF_CHECKOUT_PARAM result).
            Plane g_eff = g;
            if (cs.share >= 1) {
                g_eff.data = rbuf.data();
            }
            Plane b_eff = b;
            if (cs.share == 2) {
                b_eff.data = rbuf.data();
            }

            std::memset(out.data, kPaddingByte, out.total());
            std::memset(out2.data, kPaddingByte, out2.total());
            int32_t rc1 = compose_ptr(depth, r, g_eff, b_eff, out, same_source);
            int32_t rc2 = compose_ptr(depth, r, g_eff, b_eff, out2, same_source);
            if (rc1 != 0 || rc2 != 0) {
                std::fprintf(stderr, "compose failed for %s d%d: %d\n", cs.name, depth, rc1);
                failures++;
                continue;
            }
            if (std::memcmp(out.data, out2.data, out.total()) != 0) {
                std::fprintf(stderr, "nondeterministic output for %s d%d\n", cs.name, depth);
                failures++;
            }

            char dir[512], path[640];
            std::snprintf(dir, sizeof(dir), "%s/%s.d%d", out_root, cs.name, depth);
            std::snprintf(path, sizeof(path), "mkdir -p %s", dir);
            if (std::system(path) != 0) { failures++; continue; }

            std::snprintf(path, sizeof(path), "%s/input_r.raw", dir);
            write_file(path, rbuf.data(), rbuf.size());
            std::string sha_r = refsha::file(path);
            std::snprintf(path, sizeof(path), "%s/input_g.raw", dir);
            write_file(path, g_eff.data, (cs.share >= 1) ? rbuf.size() : gbuf.size());
            std::string sha_g = refsha::file(path);
            std::snprintf(path, sizeof(path), "%s/input_b.raw", dir);
            write_file(path, b_eff.data, (cs.share == 2) ? rbuf.size() : bbuf.size());
            std::string sha_b = refsha::file(path);
            std::snprintf(path, sizeof(path), "%s/output_expected.raw", dir);
            write_file(path, outbuf.data(), outbuf.size());
            std::string sha_out = refsha::file(path);

            std::snprintf(path, sizeof(path), "%s/manifest.json", dir);
            std::ofstream m(path);
            m << "{\n";
            m << "  \"case\": \"" << cs.name << "\",\n";
            m << "  \"condition\": \"" << cs.condition << "\",\n";
            m << "  \"depth\": " << depth << ",\n";
            m << "  \"same_source\": " << (same_source ? "true" : "false") << ",\n";
            m << "  \"width\": " << cs.out.w << ", \"height\": " << cs.out.h << ",\n";
            m << "  \"in_stride\": [" << r.row_bytes << ", " << g_eff.row_bytes << ", " << b_eff.row_bytes << "],\n";
            m << "  \"out_stride\": " << out.row_bytes << ",\n";
            m << "  \"origin\": {\n";
            m << "    \"r\": [" << cs.r.ox << ", " << cs.r.oy << "],\n";
            m << "    \"g\": [" << cs.g.ox << ", " << cs.g.oy << "],\n";
            m << "    \"b\": [" << cs.b.ox << ", " << cs.b.oy << "],\n";
            m << "    \"out\": [" << cs.out.ox << ", " << cs.out.oy << "]\n";
            m << "  },\n";
            m << "  \"size\": {\n";
            m << "    \"r\": [" << cs.r.w << ", " << cs.r.h << "],\n";
            m << "    \"g\": [" << cs.g.w << ", " << cs.g.h << "],\n";
            m << "    \"b\": [" << cs.b.w << ", " << cs.b.h << "]\n";
            m << "  },\n";
            m << "  \"sha256\": {\n";
            m << "    \"input_r\": \"" << sha_r << "\",\n";
            m << "    \"input_g\": \"" << sha_g << "\",\n";
            m << "    \"input_b\": \"" << sha_b << "\",\n";
            m << "    \"expected\": \"" << sha_out << "\"\n";
            m << "  },\n";
            m << "  \"max_abs_err\": 0, \"diff_pixels\": 0, \"nonfinite\": 0,\n";
            m << "  \"comparison_provenance\": \"values are the reference self-comparison at generation; the committed fixtures are asserted equal to 0 by the Rust core golden test (core/render-core/tests/golden.rs computes max_abs_err/diff bytes and requires byte-exact equality; nonfinite is 0 by construction - integer depths only)\",\n";
            m << "  \"padding_byte\": " << static_cast<int>(kPaddingByte) << ",\n";
            m << "  \"generated_by\": \"ref/harness (g++ -O2, make -C ref golden)\",\n";
            m << "  \"baseline_sha\": \"" << baseline << "\",\n";
            m << "  \"kernel_extract\": \"ref/kernel/rgbdelay_kernel.inc (byte-for-byte from RGBDelay.cpp)\"\n";
            m << "}\n";
            std::printf("generated %s.d%d (%s)\n", cs.name, depth, cs.condition);
        }
    }
    return failures;
}

#ifndef RGBDELAY_REF_LIB_ONLY
// Standalone golden generator (make -C ref golden). The bench library build
// (cc crate) defines RGBDELAY_REF_LIB_ONLY and links without this main.
int main(int argc, char** argv) {
    if (argc >= 3 && std::strcmp(argv[1], "--golden") == 0) {
        return generate_golden(argv[2]);
    }
    std::fprintf(stderr, "usage: harness --golden <output-dir>\n");
    return 2;
}
#endif
