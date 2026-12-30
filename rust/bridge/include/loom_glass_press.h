#ifndef LOOM_GLASS_PRESS_H
#define LOOM_GLASS_PRESS_H

#include "loom_bridge.h"

typedef struct { double width, height; } LoomPressSize;

typedef struct { double scaleX, scaleY, tx, ty; } LoomGlassTouchStretch;

LoomGlassTouchStretch loom_glass_touch_stretch(double width, double height, double x, double y, double lift);

LoomPressSize loom_glass_segment_control(const uint8_t *_Nonnull name, size_t length, const double *_Nullable advances, size_t count);

#endif
