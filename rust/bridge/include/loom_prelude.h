#ifndef LOOM_PRELUDE_H
#define LOOM_PRELUDE_H
#include "loom_bridge.h"

typedef struct {
    size_t evictions;
    bool replace, retain;
} LoomPreludeRetention;
LoomPreludeRetention loom_prelude_retain(const int64_t *_Nullable costs, size_t count, intptr_t previous, int64_t cost, intptr_t maxCount, int64_t maxCost, bool evicting);

typedef struct { LoomBridgeAnswer cache, table; } LoomPreludeCacheOpening;
LoomPreludeCacheOpening loom_prelude_cache_open(uint64_t previous, const uint8_t *_Nonnull request, size_t length, const uint8_t *_Nonnull ownKey, size_t ownLength, const uint8_t *_Nonnull bundledKey, size_t bundledLength);
LoomBridgeAnswer loom_prelude_cache_read(uint64_t cache, const char *_Nonnull id, size_t idLength, const char *_Nonnull key, size_t keyLength, bool withDocument);
bool loom_prelude_cache_store(uint64_t cache, const uint8_t *_Nonnull request, size_t length, const uint8_t *_Nonnull document, size_t documentLength);
bool loom_prelude_cache_settle(uint64_t cache, const uint8_t *_Nonnull request, size_t length);
#endif
