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
size_t loom_swipe_order(double direction, size_t count, size_t index);
bool loom_swipe_accepts(double x, double y, double left, double top, double width, double height, double opacity, double scale);
intptr_t loom_swipe_hit_button(uint64_t layout, uint64_t motion, double x, double y);
typedef struct { uint8_t action; bool stop_tracking, waiting; } LoomSwipeDelivered;
typedef struct { bool ended, replace, close; } LoomSwipeRefresh;
LoomSwipeDelivered loom_swipe_deliver(uint64_t motion, bool delivered, bool waiting, bool busy, bool enabled, bool fill, bool close_on_update);
LoomSwipeRefresh loom_swipe_refresh(bool compatible, bool equal, bool active, bool waiting);
LoomSwipeClock loom_swipe_clock(void);
bool loom_swipe_sideways(double dx, double dy);
LoomSwipeDistances loom_swipe_distances(LoomSwipeConfig config);
LoomSwipeSizing loom_swipe_metrics(double height, bool icons, double scale, double line);
LoomSwipeSizing loom_swipe_fit(double height, const LoomSwipeTitle *_Nullable titles, size_t count, bool pills, double line);
typedef struct { size_t count; double translation, interval, velocity, idle; } LoomSwipeHistory;
typedef struct { double progress, translation, velocity; } LoomSwipeDrag;
typedef struct {
    uint64_t motion, samples, rest;
    double rest_time, time, now, direction, value, velocity, sampled;
    bool supplied, flag, animated, waiting;
    uint8_t action;
} LoomSwipeStep;
typedef struct { double time; bool waiting, clear_rest; uint8_t result; } LoomSwipeOutcome;

LoomSwipeOutcome loom_swipe_step(LoomSwipeStep step, LoomSwipeConfig parameters);
LoomBridgeAnswer loom_swipe_samples(uint64_t source, const double *_Nullable values, size_t count);
bool loom_swipe_samples_copy(uint64_t id, double *_Nonnull out, size_t count);
void loom_swipe_samples_add(uint64_t id, double distance, double time);
LoomSwipeHistory loom_swipe_history(uint64_t id, double time);
LoomSwipeDrag loom_swipe_report(double distance, double speed, double width, bool rtl);
#endif
