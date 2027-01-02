// Verbatim extraction of the RGBDelay pixel-composition kernel from the legacy
// RGBDelay.cpp (branch `4` base: 428212af2793f27e65af5fab483c55a396c7b7ba).
// Extracted line range of RGBDelay.cpp: lines 11-163 (1-based, inclusive),
// byte-for-byte: zero pixel constants, kMaxChannelSources, RGBDelayIterateRefcon,
// get_channel_ptr, RGBDelayIterateT (+ 8/16 wrappers), safe_sub, compute_fast_flag.
// No code line was modified. Substituted by the harness (documented in
// ref/README.md): the iterate-suite loop, PF_COPY fast path, ERR macro paths.
// Byte-for-byte identity is checked by `ref/check-extract.sh`.

// Zero pixel constants (alpha, red, green, blue order per PF_Pixel definition)
static const PF_Pixel kZeroPixel8 = {0, 0, 0, 0};
static const PF_Pixel16 kZeroPixel16 = {0, 0, 0, 0};

// Maximum number of cached layer sources (one per RGB channel)
// We only need at most 3 unique time samples since we only have R/G/B delays
constexpr int kMaxChannelSources = 3;

struct RGBDelayIterateRefcon {
    const char* r_base{};
    const char* g_base{};
    const char* b_base{};
    A_long r_rowbytes{};
    A_long g_rowbytes{};
    A_long b_rowbytes{};
    A_long r_width{};
    A_long r_height{};
    A_long g_width{};
    A_long g_height{};
    A_long b_width{};
    A_long b_height{};
    // Offset from output local coords -> source local coords.
    // src_x = out_x + src_off_x, src_y = out_y + src_off_y
    A_long r_off_x{};
    A_long r_off_y{};
    A_long g_off_x{};
    A_long g_off_y{};
    A_long b_off_x{};
    A_long b_off_y{};
    PF_Boolean r_fast{ FALSE };
    PF_Boolean g_fast{ FALSE };
    PF_Boolean b_fast{ FALSE };
};

// Template helper function for pixel access
template<typename PixelType>
static inline const PixelType* get_channel_ptr(
    const char* base, A_long rowbytes, A_long width, A_long height,
    A_long off_x, A_long off_y, PF_Boolean fast, A_long x, A_long y)
{
    if (fast) {
        if (y < height && x < width) {
            // Check for overflow in y * rowbytes calculation
            if (y > 0 && rowbytes > LONG_MAX / y) {
                return nullptr;  // Overflow would occur
            }
            return reinterpret_cast<const PixelType*>(base + y * rowbytes) + x;
        }
        return nullptr;
    } else {
        const A_long src_x = x + off_x;
        const A_long src_y = y + off_y;
        if (src_x >= 0 && src_x < width && src_y >= 0 && src_y < height) {
            // Check for overflow in src_y * rowbytes calculation
            if (src_y > 0 && rowbytes > LONG_MAX / src_y) {
                return nullptr;  // Overflow would occur
            }
            return reinterpret_cast<const PixelType*>(base + src_y * rowbytes) + src_x;
        }
        return nullptr;
    }
}

// Template iterate function for both 8-bit and 16-bit processing
template<typename PixelType, const PixelType* ZeroPixel>
static PF_Err RGBDelayIterateT(void* refconP, A_long x, A_long y, PixelType* inP, PixelType* outP)
{
    (void)inP;
    const RGBDelayIterateRefcon* rc = reinterpret_cast<const RGBDelayIterateRefcon*>(refconP);

    const PixelType* r = get_channel_ptr<PixelType>(
        rc->r_base, rc->r_rowbytes, rc->r_width, rc->r_height,
        rc->r_off_x, rc->r_off_y, rc->r_fast, x, y);
    const PixelType* g = get_channel_ptr<PixelType>(
        rc->g_base, rc->g_rowbytes, rc->g_width, rc->g_height,
        rc->g_off_x, rc->g_off_y, rc->g_fast, x, y);
    const PixelType* b = get_channel_ptr<PixelType>(
        rc->b_base, rc->b_rowbytes, rc->b_width, rc->b_height,
        rc->b_off_x, rc->b_off_y, rc->b_fast, x, y);

    const PixelType r0 = r ? *r : *ZeroPixel;
    const PixelType g0 = g ? *g : *ZeroPixel;
    const PixelType b0 = b ? *b : *ZeroPixel;

    outP->red = r0.red;
    outP->green = g0.green;
    outP->blue = b0.blue;

    // Use max alpha for both 8-bit and 16-bit for consistency.
    // Taking the maximum preserves transparency correctly - if any channel source
    // is transparent at a pixel, the output should reflect that transparency.
    // Using sum could incorrectly make transparent areas opaque.
    outP->alpha = MAX(r0.alpha, MAX(g0.alpha, b0.alpha));

    return PF_Err_NONE;
}

// Thin wrapper for 8-bit iteration
static PF_Err RGBDelayIterate8(void* refconP, A_long x, A_long y, PF_Pixel* inP, PF_Pixel* outP)
{
    return RGBDelayIterateT<PF_Pixel, &kZeroPixel8>(refconP, x, y, inP, outP);
}

// Thin wrapper for 16-bit iteration
static PF_Err RGBDelayIterate16(void* refconP, A_long x, A_long y, PF_Pixel16* inP, PF_Pixel16* outP)
{
    return RGBDelayIterateT<PF_Pixel16, &kZeroPixel16>(refconP, x, y, inP, outP);
}

// Helper function for safe subtraction with overflow check
inline bool safe_sub(A_long a, A_long b, A_long* result) {
    // Check for overflow: if a and b have different signs, subtraction may overflow
    if ((b >= 0 && a < LONG_MIN + b) || (b < 0 && a > LONG_MAX + b)) {
        return false;  // Overflow would occur
    }
    *result = a - b;
    return true;
}

// Helper to compute fast path flag - true when source covers output completely
// off_x/off_y = output_origin - source_origin (can be positive or negative)
// For fast path, we need: source covers output area
inline PF_Boolean compute_fast_flag(A_long off_x, A_long off_y, A_long src_width, A_long src_height, A_long out_width, A_long out_height)
{
    // Fast path requires source to completely cover output region
    // When off_x <= 0: source starts at or before output (to the left/above)
    // When off_y <= 0: source starts at or before output (above)

    // Check basic conditions first
    if (off_x > 0 || off_y > 0) {
        return FALSE;
    }

    // Check for overflow in subtraction before comparison
    // If off_x is very negative, out_width - off_x could overflow
    A_long required_width;
    if (off_x < 0 && out_width > LONG_MAX + off_x) {
        // Would overflow: required width exceeds maximum
        return FALSE;
    }
    required_width = out_width - off_x;

    A_long required_height;
    if (off_y < 0 && out_height > LONG_MAX + off_y) {
        // Would overflow: required height exceeds maximum
        return FALSE;
    }
    required_height = out_height - off_y;

    // src_width >= out_width - off_x: source is wide enough to cover output
    // src_height >= out_height - off_y: source is tall enough to cover output
    return (src_width >= required_width && src_height >= required_height) ? TRUE : FALSE;
}
