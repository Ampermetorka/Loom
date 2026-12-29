#ifndef LOOM_SWIPE_SCENE_H
#define LOOM_SWIPE_SCENE_H

#include "loom_scroll.h"

typedef struct { double frame_rate, fill_hold, update_timeout; } LoomSwipeClock;
typedef struct { double open, confirmation, armed; } LoomSwipeDistances;
typedef struct { double width; uint8_t icon; } LoomSwipeTitle;
typedef struct { double width, height; } LoomSwipeSize;
typedef struct {
    double scale;
    LoomSwipeSize shape;
    double slot, title, icon, radius, expansion, spacing, edge;
} LoomSwipeSizing;
typedef struct {
    double scale, width, inset, surface_z;
    LoomSwipeSize surface;
    bool strip_follows, surface_follows;
} LoomSwipeMount;

LoomSwipeClock loom_swipe_clock(void);
bool loom_swipe_sideways(double dx, double dy);
LoomSwipeDistances loom_swipe_distances(LoomSwipeConfig config);
LoomSwipeSizing loom_swipe_metrics(double height, bool icons, double scale, double line);
LoomSwipeSizing loom_swipe_fit(double height, const LoomSwipeTitle *_Nullable titles, size_t count, bool pills, double line);
LoomSwipeMount loom_swipe_mount(double width, double height, double trailing, double inset, double scale, bool masked, bool held, bool flat, bool contents);

typedef struct {
    double now, x, y, translation;
    bool settle, surface, strip_follows, surface_follows;
} LoomSwipeDraw;

typedef struct {
    double x, y;
    size_t index, start, count;
    uint8_t part, property, path, remove;
} LoomSwipeLayerUpdate;

typedef struct { double time, x, y, relative; } LoomSwipeKey;
typedef struct { double time; size_t button; bool playing; } LoomSwipeIconChange;
typedef struct {
    LoomBridgeAnswer rest;
    double duration, end, wake, offset;
    size_t updates, keys, icons;
    uint64_t generation;
} LoomSwipeBatch;

typedef struct { double deadline; uint64_t generation; bool drag, deferred; } LoomSwipeRender;
typedef struct { double time; bool draw, rest; } LoomSwipeWake;

double loom_swipe_idle_delay(bool sampled, double interval);
void loom_swipe_advance_to(uint64_t motion, double from, double now);
LoomSwipeRender loom_swipe_render(uint64_t stage, uint64_t motion, double now, double idle_delay);
LoomSwipeWake loom_swipe_wake(uint64_t stage, uint64_t motion, double time, double now, bool live);
bool loom_swipe_current(uint64_t stage, uint64_t generation);
bool loom_swipe_waiting(uint64_t stage);
LoomBridgeAnswer loom_swipe_stage(uint64_t layout);
LoomSwipeBatch loom_swipe_draw(uint64_t stage, uint64_t motion, LoomSwipeDraw frame, const uint8_t *_Nullable icons, size_t buttons, LoomSwipeLayerUpdate *_Nonnull updates, size_t capacity);
bool loom_swipe_keys(uint64_t stage, LoomSwipeKey *_Nonnull output, size_t count);
LoomSwipeIconChange loom_swipe_icon_change(uint64_t stage, size_t index);

#endif
