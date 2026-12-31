#ifndef LOOM_AUDIO_H
#define LOOM_AUDIO_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_audio_decode_file(const uint8_t *_Nonnull input, size_t length, size_t room);

#endif
