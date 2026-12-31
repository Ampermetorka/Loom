#ifndef LOOM_PHYSICS_2D_H
#define LOOM_PHYSICS_2D_H

#include "loom_bridge.h"
#include "loom_scroll.h"

typedef struct { double ax, ay, bx, by, elevation, scale; } LoomOverlayFlight;
typedef struct { LoomControlRect frame; double duration; LoomOverlayFlight flight; } LoomOverlayPlan;
LoomOverlayPlan loom_overlay_plan(const uint8_t *_Nonnull bytes, size_t count, LoomControlRect start, LoomControlRect target, bool flies, bool rtl);

#endif
