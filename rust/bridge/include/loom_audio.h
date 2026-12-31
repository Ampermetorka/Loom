#ifndef LOOM_AUDIO_H
#define LOOM_AUDIO_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_audio_files_open(const uint8_t *_Nonnull path, size_t length, bool is_found, bool starts, size_t most_bytes, const uint8_t *_Nullable advice, size_t advice_length);

#endif
