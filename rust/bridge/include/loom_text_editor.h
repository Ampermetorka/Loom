#ifndef LOOM_TEXT_EDITOR_H
#define LOOM_TEXT_EDITOR_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_editor_open(uint64_t id, const uint8_t *_Nonnull input, size_t count);
LoomBridgeAnswer loom_editor_lay(uint64_t id, const uint8_t *_Nonnull input, size_t count);
typedef struct { size_t anchor, head; bool isUpstream, hasGoal; double x, y; } LoomEditorPose;
LoomEditorPose loom_editor_target(uint64_t id, const char *_Nonnull name, size_t length, LoomEditorPose pose,
    bool moving, double height, bool windows, bool mac, const size_t *_Nullable cuts, size_t count,
    intptr_t wordStart, size_t wordLength);
typedef struct { size_t index, character, letter, nearest; bool isUpstream; } LoomEditorHit;
LoomEditorHit loom_editor_hit(uint64_t id, double x, double y);
LoomBridgeAnswer loom_editor_frames(uint64_t id, const uint8_t *_Nonnull input, size_t count);

#endif
