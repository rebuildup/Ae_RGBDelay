// Minimal After Effects SDK type stubs for the RGBDelay reference harness.
//
// The reference harness compiles the legacy pixel-composition kernel
// (ref/kernel/rgbdelay_kernel.inc) without the AE SDK. Only the types and
// macros the kernel touches are defined here, with the same memory layout the
// SDK guarantees:
//   - PF_Pixel   { u8  alpha, red, green, blue }  - AE-native ARGB memory order
//   - PF_Pixel16 { u16 alpha, red, green, blue }  - AE-native ARGB, 0..32768 scale
// Channel specification is LOGICAL (4ch premultiplied); the physical byte order
// is whatever the AE host lays out (PF_Pixel member order) and is passed through
// with no swizzle - the kernel is bit-identical to the legacy implementation.
//   - A_long     = 32-bit signed integer (SDK: int32_t)
// Substituted surface (must stay in sync with ref/README.md):
//   AEGP_SuiteHandler, PF_iterate8Suite1/PF_iterate16Suite1, PF_COPY,
//   PF_CHECKOUT_PARAM/PF_CHECKIN_PARAM are NOT stubbed here; the harness
//   replaces their behavior at the call site and records each substitution.
#pragma once

#include <cstdint>
#include <climits>

typedef int32_t A_long;
typedef unsigned char PF_Boolean;
typedef int PF_Err;

#ifndef TRUE
#define TRUE 1
#endif
#ifndef FALSE
#define FALSE 0
#endif

#define PF_Err_NONE 0

typedef struct PF_Pixel {
    unsigned char alpha;
    unsigned char red;
    unsigned char green;
    unsigned char blue;
} PF_Pixel;

typedef struct PF_Pixel16 {
    uint16_t alpha;
    uint16_t red;
    uint16_t green;
    uint16_t blue;
} PF_Pixel16;

#ifndef MAX
#define MAX(a, b) ((a) > (b) ? (a) : (b))
#endif
