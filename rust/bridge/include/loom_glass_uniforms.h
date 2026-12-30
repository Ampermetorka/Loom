#ifndef LOOM_GLASS_UNIFORMS_H
#define LOOM_GLASS_UNIFORMS_H

#include "loom_bridge.h"

#define LOOM_GLASS_PANEL 0u
#define LOOM_GLASS_TINT 1u
#define LOOM_GLASS_FOREGROUND 2u
#define LOOM_GLASS_RIM 3u
#define LOOM_GLASS_VIBRANT 4u
#define LOOM_GLASS_SDF 5u
#define LOOM_GLASS_FLAGS 6u

#define LOOM_GLASS_UNIFORM_COUNT 333
#define LOOM_GLASS_MAX_ELEMENTS 16
#define LOOM_GLASS_U_ELEMENT_COUNT 130
#define LOOM_GLASS_U_ELEMENTS 136
#define LOOM_GLASS_U_ELEMENT_STRIDE 12
#define LOOM_GLASS_U_SHAPE_XFORM 328
#define LOOM_GLASS_U_BACKDROP_CLARITY 332


uint32_t loom_glass_uniforms(uint32_t kind, const uint64_t *_Nonnull words, size_t count,
                             float *_Nonnull values, size_t length);
typedef struct { intptr_t x, y; } LoomGlassPixels;
typedef struct { double x, y, width, height; } LoomGlassFrame;
typedef struct { double x, y; } LoomGlassPair;
typedef struct { LoomGlassPair origin; intptr_t width, height; double texels; } LoomGlassCapture;
typedef struct {
    LoomGlassFrame shape;
    LoomGlassPair canvas;
    double scale, backdrop, margin, pad, apron, reach, outset;
    intptr_t noBase;
    bool yUp, stretch;
} LoomGlassPlanRequest;
typedef struct {
    double c, cpx;
    bool downsampleCapture, yUp;
    intptr_t windowTexels[2], capOrigin[2], capSize[2], l0Origin[2], dst0[2];
    bool noBaseMip;
    intptr_t mips, nTop;
    double radiusL0, apron;
    intptr_t grid;
    bool captureHalf;
    double extent[2];
} LoomGlassPyramid;
typedef struct {
    LoomGlassCapture capture;
    bool skipsPyramid, captureLossyByRule, pyramidLossyByRule;
    LoomGlassPixels texCoordBase, capOriginCanvas, storedSize;
} LoomGlassDerived;
typedef struct {
    LoomGlassPyramid pyramid;
    LoomGlassCapture geometry;
    LoomGlassFrame canvas;
    LoomGlassPixels originPixels, rootPixels, size;
} LoomGlassPlan;
LoomGlassPlan loom_glass_plan(LoomGlassPlanRequest request, const double *_Nullable frames, size_t count, const double *_Nonnull numbers, size_t length, uint64_t low, uint64_t high, const char *_Nonnull format, size_t format_length);
LoomGlassDerived loom_glass_geometry(LoomGlassPyramid plan);
uint32_t loom_glass_recipe(const double *_Nonnull input, size_t count, double *_Nonnull values, size_t length);

#endif
