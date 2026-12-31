#ifndef LOOM_EDITOR_SELECTION_H
#define LOOM_EDITOR_SELECTION_H

#include "loom_bridge.h"

typedef struct {
    uint32_t action;
    bool multiline, checked;
    uint64_t session;
    size_t limit;
    int64_t start, end, position, count;
} LoomFieldInput;
typedef struct {
    LoomBridgeAnswer text;
    size_t anchor, caret, start, end, undo;
    uint64_t commits;
    size_t batch;
    uint64_t session;
    bool typing, deleting, redo, revertible, accepted, changed, selected, marked, committed, rejected;
} LoomFieldOutput;
LoomBridgeAnswer loom_field_edit_open(uint64_t id, const uint8_t *_Nullable text, size_t length, uint64_t session, uint64_t context);
bool loom_field_edit_equal(uint64_t a, uint64_t b, bool full);
LoomBridgeAnswer loom_field_edit_committed(uint64_t id);
LoomFieldOutput loom_field_edit(uint64_t id, LoomFieldInput request, const uint8_t *_Nullable text, size_t length, const uint8_t *_Nullable allow, size_t size, const size_t *_Nullable pairs, size_t count);

#endif
