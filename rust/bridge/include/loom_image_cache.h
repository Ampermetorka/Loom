#ifndef LOOM_IMAGE_CACHE_H
#define LOOM_IMAGE_CACHE_H
#include "loom_bridge.h"

typedef struct {
    intptr_t countLimit, byteLimit, volatileByteLimit;
    double idleTimeout, closedScopeGrace, volatileAfter, sweepInterval;
} LoomImageStoragePolicy;
#ifdef __clang__
#define LOOM_CACHE_NAME(name) __attribute__((swift_name(name)))
#else
#define LOOM_CACHE_NAME(name)
#endif

intptr_t loom_image_volatile_limit(intptr_t bytes);
bool loom_image_expired(LoomImageStoragePolicy policy, double used, bool orphaned, double closed, double now);
double loom_image_due(LoomImageStoragePolicy policy, double earliest, double used, bool orphaned, double closed, bool purged, bool parks, double now);
bool loom_image_keeps_timer(bool scheduled, double time, double target);
uint8_t loom_image_scope_exit(LoomImageStoragePolicy policy, intptr_t remaining);
size_t loom_image_regions(intptr_t *_Nullable lengths, size_t count, intptr_t limit);
#undef LOOM_CACHE_NAME
#endif
