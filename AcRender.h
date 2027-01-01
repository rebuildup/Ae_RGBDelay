// AcRender.h - C ABI boundary declarations for the RGBDelay render core.
//
// The implementation lives in core/render-ffi (Rust, staticlib
// `rgbdelay_render`); the C++ host layer keeps SDK calls, parameter checkout
// lifetime, time resolution and same-time reference sharing, and delegates the
// pixel composition (offsets, fast path, per-pixel channel merge) to the core.
//
// Contract: docs/spec/render-core-contract.md (Issue #4). The struct layouts
// below must stay in sync with core/render-ffi/src/lib.rs (AcGeometry,
// AcBuffer, AcSource, AcParams, AcStatus).
#ifndef AC_RENDER_H
#define AC_RENDER_H

#include <cstdint>
#include <cstddef>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct AcGeometry {
    uint32_t width;
    uint32_t height;
    size_t row_bytes; /* bytes per row, padding included */
} AcGeometry;

typedef struct AcBuffer {
    uint8_t* ptr; /* pixel data (PF_LayerDef::data) */
    AcGeometry geom;
    uint8_t depth; /* 8 or 16 (32bpc is outside the legacy contract) */
} AcBuffer;

typedef struct AcSource {
    AcBuffer* buf;
    int32_t origin_x; /* PF_LayerDef::origin_x (A_long) */
    int32_t origin_y;
} AcSource;

typedef struct AcParams {
    AcSource red;
    AcSource green;
    AcSource blue;
    int32_t out_origin_x;
    int32_t out_origin_y;
    uint8_t same_source; /* 1 when R/G/B resolved to the identical PF_LayerDef */
} AcParams;

typedef enum AcStatus {
    AcStatus_Ok = 0,
    AcStatus_NullArgument = 1,
    AcStatus_InvalidGeometry = 2,
    AcStatus_BufferTooSmall = 3,
    AcStatus_UnsupportedDepth = 4,
    AcStatus_Misaligned = 5,
    AcStatus_Aliased = 6,
    AcStatus_Overflow = 7,
    AcStatus_Panic = 8,
    AcStatus_Internal = 9
} AcStatus;

/* Composes one frame. `err` (optional) receives the same status as the return
 * value. Never unwinds across this boundary. */
AcStatus rgbdelay_render_frame(const AcParams* params,
                               AcBuffer* output,
                               AcStatus* err);

#ifdef __cplusplus
}
#endif

#endif /* AC_RENDER_H */
