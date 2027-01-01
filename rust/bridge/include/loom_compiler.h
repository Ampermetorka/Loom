#ifndef LOOM_COMPILER_H
#define LOOM_COMPILER_H

#include "loom_page.h"

LoomBridgeAnswer loom_screen_inputs(uint64_t mode, const uint8_t *_Nonnull data, size_t length);
LoomBridgeAnswer loom_compiler_run(LoomPageAsk _Nonnull ask);

LoomBridgeAnswer loom_compiler_highlight(uint64_t reserved, const uint8_t *_Nonnull source, size_t length);

#endif
