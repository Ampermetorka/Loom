#ifndef LOOM_EDITOR_SELECTION_H
#define LOOM_EDITOR_SELECTION_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_field_edit(const uint8_t *_Nullable text, size_t length, const uint8_t *_Nullable allow, size_t size);

#endif
