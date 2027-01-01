#ifndef LOOM_CODE_EDITOR_H
#define LOOM_CODE_EDITOR_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_code_literal(uint64_t limit, const uint8_t *_Nonnull input, size_t length);
LoomBridgeAnswer loom_code_chrome(bool dark);

#endif
