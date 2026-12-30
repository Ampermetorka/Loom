#ifndef LOOM_RADIAL_H
#define LOOM_RADIAL_H

#include "loom_bridge.h"
#include "loom_painting.h"

#define LOOM_RADIAL_VOICE 3u
#define LOOM_RADIAL_VOICE_OUTLINE 4u
#define LOOM_VOICE_INPUTS 14
#define LOOM_VOICE_WAVE 50
#define LOOM_VOICE_FRAME 104

uint32_t loom_radial_frames(uint32_t kind, double time, const void *_Nonnull model, size_t count, void *_Nonnull output, size_t length);
typedef struct { double x, y, width, height; } LoomBlurRect;
typedef struct { LoomBlurRect gradient, solid; } LoomBlurFrames;
LoomBlurFrames loom_blur_frames(double width, double height, double shown, double edge, bool top);
uint32_t loom_blur_stops(double *_Nonnull output, size_t length);

#endif
