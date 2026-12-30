#ifndef LOOM_RADIAL_H
#define LOOM_RADIAL_H

#include "loom_bridge.h"
#include "loom_painting.h"

uint32_t loom_radial_frames(const void *_Nonnull model, size_t count, void *_Nonnull output, size_t length);
typedef struct { double x, y, width, height; } LoomBlurRect;
typedef struct { LoomBlurRect gradient, solid; } LoomBlurFrames;
LoomBlurFrames loom_blur_frames(double width, double height, double shown, double edge, bool top);
uint32_t loom_blur_stops(double *_Nonnull output, size_t length);

#endif
