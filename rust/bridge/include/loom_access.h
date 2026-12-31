#ifndef LOOM_ACCESS_H
#define LOOM_ACCESS_H
#include "loom_scroll.h"
typedef struct { uint8_t role; bool hidden, secret; } LoomSpokenRole;
LoomSpokenRole loom_access_role(const uint8_t *_Nonnull name, size_t length);
typedef struct { LoomControlRect bounds; double shown; uint32_t slide; } LoomSpokenSurface;
typedef struct { uint64_t page, identity, revision; uint32_t instance; } LoomSpokenPlace;
LoomBridgeAnswer loom_access_tree(uint64_t id, bool sensitive, LoomSpokenSurface surface, double x, double y, uint64_t focus, const uint32_t *recited, size_t count, const uint8_t *shown, size_t length);
LoomControlRect loom_access_bounds(LoomSpokenPlace item, LoomSpokenSurface surface, bool clipped, LoomControlRect part);
#endif
