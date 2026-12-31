#ifndef LOOM_EDITOR_SELECTION_H
#define LOOM_EDITOR_SELECTION_H

#include "loom_bridge.h"

typedef struct {
    uint32_t action;
    bool multiline;
    size_t limit;
    int64_t start, end, position, count;
} LoomFieldInput;
typedef struct {
    LoomBridgeAnswer text;
    size_t anchor, caret, start, end, undo;
    bool typing, deleting, redo, revertible, accepted;
} LoomFieldOutput;
LoomBridgeAnswer loom_field_edit_open(uint64_t id, const uint8_t *_Nullable text, size_t length);
bool loom_field_edit_equal(uint64_t a, uint64_t b);
LoomBridgeAnswer loom_field_edit_committed(uint64_t id);
LoomFieldOutput loom_field_edit(uint64_t id, LoomFieldInput request, const uint8_t *_Nullable text, size_t length, const uint8_t *_Nullable allow, size_t size, const size_t *_Nullable pairs, size_t count);

#endif
