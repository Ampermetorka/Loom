#ifndef LOOM_TEXT_TOOLS_H
#define LOOM_TEXT_TOOLS_H

#include "loom_bridge.h"

uint32_t loom_text_links(const uint16_t *_Nonnull text, size_t length, uint32_t *_Nonnull answer, size_t count);
size_t loom_text_link_batch(const uint16_t *_Nonnull text, size_t length, size_t start, void *_Nonnull answer, size_t count);
bool loom_text_has_complete_link_tail(const uint16_t *_Nonnull text, size_t length, size_t start, size_t end);

typedef struct { size_t left, top, width, height, bytes; } LoomTextMask;
LoomTextMask loom_text_mask(uint8_t *_Nonnull data, size_t length, size_t width, size_t height, size_t stride, bool colored);
bool loom_text_masks_touch(const uint8_t *_Nonnull first, size_t count, size_t width, size_t height,
                           const uint8_t *_Nonnull second, size_t length, size_t other_width, size_t other_height, intptr_t dx, intptr_t dy);
typedef struct { intptr_t x, y; double fraction, rise; uint32_t key; } LoomGlyphPosition;
LoomGlyphPosition loom_text_position(uint16_t glyph, double x, double y, double height, uint32_t steps, double color_offset);

typedef struct { int64_t index; double x, advance; } LoomPieceGlyph;
typedef struct { size_t start, end; double left, right; } LoomPieceSpan;
size_t loom_text_piece_spans(const LoomPieceGlyph *_Nonnull glyphs, size_t count, int64_t start, int64_t end, bool slabs, bool token, double edge, LoomPieceSpan *_Nonnull spans);
typedef struct { double x, y, width, height; } LoomPieceClip;
LoomPieceClip loom_text_piece_clip(double left, double right, double edge, double origin, double scale, double offset, double inverse, bool underline, double y, double height);

typedef struct { size_t old_start, old_end, new_start, new_end; } LoomTextWindow;

LoomTextWindow loom_text_window(const uint16_t *_Nonnull old, size_t old_count, const uint16_t *_Nonnull next, size_t new_count, bool spaces);
uint32_t loom_text_pairs(const uint16_t *_Nonnull old, size_t old_count, const uint16_t *_Nonnull next, size_t new_count, LoomTextWindow window, bool whole, uint32_t *_Nonnull matches, size_t count);

typedef struct {
    int64_t offset, length;
    size_t replacement_start, replacement_end;
} LoomTextEditMark;
// replacement_end < replacement_start means there is no replacement.
LoomBridgeAnswer loom_text_edits(const uint8_t *_Nullable text, size_t length, const LoomTextEditMark *_Nullable marks, size_t count, const uint8_t *_Nullable replacements, size_t replacement_count);
LoomBridgeAnswer loom_field_text_runs(const uint8_t *_Nullable text, size_t length, const int64_t *_Nullable starts, size_t count, const int64_t *_Nullable backwards, size_t backwards_count);

#endif
