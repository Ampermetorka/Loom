#ifndef LOOM_IMAGE_CACHE_H
#define LOOM_IMAGE_CACHE_H
#include "loom_bridge.h"

typedef struct {
    intptr_t countLimit, byteLimit, volatileByteLimit;
    double idleTimeout, closedScopeGrace, volatileAfter, sweepInterval;
} LoomImageStoragePolicy;

typedef struct {
    bool expired, overLimit, evictable, leavesFirst;
} LoomImageRemoval;

typedef struct {
    double earliest, delay;
    bool mayPark, idle;
} LoomImageTiming;

intptr_t loom_image_volatile_limit(intptr_t bytes);
LoomImageRemoval loom_image_expired(LoomImageStoragePolicy policy, double used, bool orphaned, double closed, double now,
    intptr_t count, intptr_t cost, intptr_t parked, bool resident, bool otherOrphaned, double otherUsed);
LoomImageTiming loom_image_due(LoomImageStoragePolicy policy, double earliest, double used, bool orphaned, double closed,
    bool purged, bool parks, double now, bool sample, bool rejected);
bool loom_image_keeps_timer(bool scheduled, double time, double target);
uint8_t loom_image_scope_exit(LoomImageStoragePolicy policy, intptr_t remaining);
size_t loom_image_regions(intptr_t *_Nullable lengths, size_t count, intptr_t limit);
#endif
