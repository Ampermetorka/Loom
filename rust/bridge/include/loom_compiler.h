#ifndef LOOM_COMPILER_H
#define LOOM_COMPILER_H

#include "loom_page.h"

LoomBridgeAnswer loom_screen_inputs(uint64_t mode, const uint8_t *_Nonnull data, size_t length);
LoomBridgeAnswer loom_compiler_run(LoomPageAsk _Nonnull ask);

#endif
