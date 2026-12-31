#ifndef LOOM_TERRAIN_PARTICLES_H
#define LOOM_TERRAIN_PARTICLES_H

#include "loom_bridge.h"
#include "loom_scroll.h"

typedef struct { double x, y, width, height, births; uint64_t stream; double from, until; } LoomDustWord;
typedef struct { double offset, local; bool frozen; } LoomDustClock;
typedef struct { uint64_t made; size_t count; bool filled, changed; } LoomDustUpdate;
LoomDustUpdate loom_dust_words(LoomDustUpdate state, const LoomDustWord *_Nullable words, size_t count,
                                const LoomControlRect *_Nullable rects, size_t length, double rate, LoomDustClock clock,
                                LoomDustWord *_Nullable out, size_t capacity);

#endif
