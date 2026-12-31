#ifndef LOOM_PHYSICS_2D_H
#define LOOM_PHYSICS_2D_H

#include "loom_bridge.h"
#include "loom_scroll.h"

typedef struct { double ax, ay, bx, by, elevation, scale; } LoomOverlayFlight;
typedef struct { LoomControlRect frame; double duration; LoomOverlayFlight flight; } LoomOverlayPlan;
LoomOverlayPlan loom_overlay_plan(const uint8_t *_Nonnull bytes, size_t count, LoomControlRect start, LoomControlRect target, bool flies, bool rtl);


typedef struct {
    size_t bodies, joints, particles, containers;
    double seconds, fps, milliseconds;
    size_t slowFrames, steps;
    double hz;
    size_t moving, fixed;
    double gameFPS, gameHz;
    size_t gameSteps;
    double cpu;
    size_t overSeconds;
    double idle;
    size_t sprites, pixels, frames;
    bool games;
} LoomPhysicsBudget;
typedef struct { uint64_t actions; bool focused, visible; } LoomPhysicsBudgetInput;

bool loom_page_physics_budget(uint64_t page, bool enabled, LoomPhysicsBudget limits, LoomPhysicsBudgetInput input);

#endif
