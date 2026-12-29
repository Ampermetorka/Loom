#ifndef LOOM_PRELUDE_H
#define LOOM_PRELUDE_H
#include "loom_bridge.h"

typedef struct {
    size_t evictions;
    bool replace, retain;
} LoomPreludeRetention;
LoomPreludeRetention loom_prelude_retain(const int64_t *_Nullable costs, size_t count, intptr_t previous, int64_t cost, intptr_t maxCount, int64_t maxCost, bool evicting);
#endif
