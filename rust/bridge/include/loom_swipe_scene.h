#ifndef LOOM_SWIPE_SCENE_H
#define LOOM_SWIPE_SCENE_H

#include "loom_scroll.h"

typedef struct { double width; uint8_t icon; } LoomSwipeTitle;
typedef struct { double width, height; } LoomSwipeSize;
typedef struct {
    double scale;
    LoomSwipeSize shape;
    double slot, title, icon, radius, expansion, spacing, edge;
} LoomSwipeSizing;
bool loom_swipe_sideways(double dx, double dy);
LoomSwipeSizing loom_swipe_metrics(double height, bool icons, double scale, double line);
LoomSwipeSizing loom_swipe_fit(double height, const LoomSwipeTitle *_Nullable titles, size_t count, bool pills, double line);
bool loom_swipe_step(uint64_t motion, double direction, double time, double now, bool animated);
#endif
