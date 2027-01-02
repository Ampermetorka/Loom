#ifndef LOOM_TEXT_EDITOR_H
#define LOOM_TEXT_EDITOR_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_editor_open(uint64_t id, const uint8_t *_Nonnull input, size_t count);
LoomBridgeAnswer loom_editor_lay(uint64_t id, const uint8_t *_Nonnull input, size_t count);
typedef struct { size_t anchor, head; bool isUpstream, hasGoal; double x, y; } LoomEditorPose;
typedef enum __attribute__((enum_extensibility(open))) {
    LoomEditorPermissionPass, LoomEditorPermissionDeny, LoomEditorPermissionAllow,
    LoomEditorPermissionPaste, LoomEditorPermissionUndo, LoomEditorPermissionRedo, LoomEditorPermissionSpeaking
} LoomEditorPermission;
typedef enum __attribute__((enum_extensibility(open))) {
    LoomEditorCommandHost, LoomEditorCommandConsume, LoomEditorCommandMove, LoomEditorCommandSelectAll,
    LoomEditorCommandCopy, LoomEditorCommandCut, LoomEditorCommandDelete, LoomEditorCommandErase,
    LoomEditorCommandPaste, LoomEditorCommandPasteRich, LoomEditorCommandUndo, LoomEditorCommandRedo,
    LoomEditorCommandNewline, LoomEditorCommandTab
} LoomEditorCommand;
typedef struct { bool command, editable, secure, rich; size_t length; } LoomEditorQuery;
typedef struct { LoomEditorPose pose; LoomEditorPermission permission; LoomEditorCommand command; } LoomEditorTarget;
LoomEditorTarget loom_editor_target(uint64_t id, const char *_Nonnull name, size_t length, LoomEditorPose pose,
    bool moving, double height, bool windows, bool mac, intptr_t wordStart, size_t wordLength, LoomEditorQuery query);
typedef struct { size_t index, character, letter, nearest; bool isUpstream; } LoomEditorHit;
LoomEditorHit loom_editor_hit(uint64_t id, double x, double y);
LoomBridgeAnswer loom_editor_frames(uint64_t id, const uint8_t *_Nonnull input, size_t count);

#endif
