#ifndef LOOM_ASSET_VALUES_H
#define LOOM_ASSET_VALUES_H

#include "loom_bridge.h"

typedef struct { size_t input_bytes, nodes, depth; } LoomAssetLimits;

LoomBridgeAnswer loom_asset_values_json(const uint8_t *_Nonnull input, size_t length, LoomAssetLimits limits, bool requires_record, bool unique_keys);
LoomBridgeAnswer loom_asset_values_archive(const uint8_t *_Nonnull input, size_t length);
LoomBridgeAnswer loom_asset_values_store(const uint8_t *_Nonnull input, size_t length, LoomAssetLimits limits, bool is_blob);
bool loom_asset_values_check(const uint8_t *_Nonnull payload, size_t length, LoomAssetLimits limits);

#endif
