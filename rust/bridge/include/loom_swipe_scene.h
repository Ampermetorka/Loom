#ifndef LOOM_SWIPE_SCENE_H
#define LOOM_SWIPE_SCENE_H

#include "loom_bridge.h"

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
} LoomSwipeBatch;

LoomBridgeAnswer loom_swipe_stage(uint64_t layout);
LoomSwipeBatch loom_swipe_draw(uint64_t stage, uint64_t motion, LoomSwipeDraw frame, const uint8_t *_Nullable icons, size_t buttons, LoomSwipeLayerUpdate *_Nonnull updates, size_t capacity);
bool loom_swipe_keys(uint64_t stage, LoomSwipeKey *_Nonnull output, size_t count);
LoomSwipeIconChange loom_swipe_icon_change(uint64_t stage, size_t index);

#endif
