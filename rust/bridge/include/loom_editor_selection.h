#ifndef LOOM_EDITOR_SELECTION_H
#define LOOM_EDITOR_SELECTION_H

#include "loom_bridge.h"

typedef struct {
    size_t start, end;
    double lead, baseline, width;
    bool rtl;
} LoomFieldHitLine;
typedef struct {
    uint32_t byte;
    float left, right;
    uint32_t count;
    bool rtl;
} LoomFieldGlyph;
typedef struct {
    float (*x)(uint32_t, uint32_t, uint32_t);
    uint32_t (*byte)(uint32_t, uint32_t, float);
    LoomFieldGlyph (*glyph)(uint32_t, uint32_t, uint32_t);
    uint32_t (*extents)(uint32_t, uint32_t, uint32_t, uint32_t);
    float (*edge)(uint32_t, uint32_t, uint32_t, uint32_t, uint32_t, bool);
    uint32_t block;
    bool mixed, secure, wraps, hint, trailing, suffix, multiline;
    double scroll, shift, overflow, textWidth;
    double left, hang, top, ascent, descent, areaX, areaY, width, height;
    size_t held, row;
    bool atGlyph;
} LoomFieldShape;
typedef struct {
    size_t offset, line;
    double x, y, width, height, column;
    bool atGlyph, available;
    LoomBridgeAnswer parts;
} LoomFieldHit;
LoomBridgeAnswer loom_field_stops(void);
LoomFieldHit loom_field_hit(uint64_t id, uint64_t stops, LoomFieldShape shape, const LoomFieldHitLine *lines, size_t count, const uint8_t *text, size_t size,
                            const uint8_t *prefix, size_t head, uint32_t kind, size_t offset, int64_t step, double x, double y);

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
