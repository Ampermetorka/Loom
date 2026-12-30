#ifndef LOOM_ACCESS_H
#define LOOM_ACCESS_H
#include "loom_scroll.h"
bool loom_access_single_link(const uint8_t *_Nonnull text, size_t length, intptr_t start, intptr_t count);
uint8_t loom_access_flags(const uint8_t *_Nonnull name, size_t length);
uint8_t loom_access_shown_frame(bool clipped, bool offscreen, bool trusted, bool visible);

uint8_t loom_access_named(const uint8_t *_Nonnull name, size_t length);
double loom_access_distance(double start, double end, double low, double high);
typedef struct { LoomControlRect bounds; double shown; uint32_t slide; } LoomSpokenSurface;
typedef struct { uint64_t page, identity, revision; uint32_t instance; } LoomSpokenPlace;
LoomBridgeAnswer loom_access_tree(uint64_t id, bool sensitive, LoomSpokenSurface surface, double x, double y, uint64_t focus, const uint32_t *recited, size_t count, const uint8_t *shown, size_t length);
LoomControlRect loom_access_bounds(LoomSpokenPlace item, LoomSpokenSurface surface, bool clipped);
#endif
