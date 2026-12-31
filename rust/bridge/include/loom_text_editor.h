#ifndef LOOM_TEXT_EDITOR_H
#define LOOM_TEXT_EDITOR_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_editor_open(uint64_t id, const uint8_t *_Nonnull input, size_t count);
LoomBridgeAnswer loom_editor_lay(uint64_t id, const uint8_t *_Nonnull input, size_t count);
LoomBridgeAnswer loom_editor_move(uint64_t id, const uint8_t *_Nonnull input, size_t count);
LoomBridgeAnswer loom_editor_delete(uint64_t id, const uint8_t *_Nonnull input, size_t count);
typedef struct { size_t index, character, letter, nearest; bool isUpstream; } LoomEditorHit;
LoomEditorHit loom_editor_hit(uint64_t id, double x, double y);
LoomBridgeAnswer loom_editor_frames(uint64_t id, const uint8_t *_Nonnull input, size_t count);

#endif
