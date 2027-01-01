#ifndef LOOM_LANGUAGE_SERVER_H
#define LOOM_LANGUAGE_SERVER_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_cli_request(uint64_t unused, const uint8_t *_Nonnull input, size_t length);
uint32_t loom_cli_run(uint64_t unused, const uint8_t *_Nonnull launch, size_t length, uint8_t *_Nonnull code, size_t count);

LoomBridgeAnswer loom_live_open(double debounce, double longest);
LoomBridgeAnswer loom_mock_bind(uint64_t unused, const uint8_t *_Nonnull scripts, size_t length);

#endif
