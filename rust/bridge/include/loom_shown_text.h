#ifndef LOOM_SHOWN_TEXT_H
#define LOOM_SHOWN_TEXT_H
#include "loom_scroll.h"
typedef struct { LoomControlRect frame, bounds; bool concealed; } LoomInlinePlacement;
typedef struct { bool all, partial; } LoomInlineVisibility;
LoomInlinePlacement loom_inline_place(LoomControlRect rect, double dx, double dy, LoomControlRect bounds, bool first, bool spoiler, bool revealed);
bool loom_inline_concealed(LoomControlRect frame, LoomControlRect spoiler);
LoomInlineVisibility loom_inline_visibility(LoomControlRect bounds, LoomControlRect visible);
bool loom_inline_intersects(LoomControlRect frame, LoomControlRect visible);
typedef struct { intptr_t start, end; } LoomShownRange;
uint8_t loom_shown_unit(intptr_t clicks, bool whole);
LoomShownRange loom_shown_extend(intptr_t start, intptr_t end, intptr_t index);
LoomShownRange loom_field_unit(uint64_t id, const uint8_t *_Nonnull text, size_t length, const size_t *_Nonnull cuts, size_t entries, size_t offset, uint32_t action, bool forward, bool windows);
size_t loom_field_location(const uint8_t *_Nonnull text, size_t length, const uint8_t *_Nonnull previous, size_t size, size_t start, size_t end);
LoomShownRange loom_shown_range(const uint8_t *_Nonnull text, size_t count, intptr_t offset, bool utf16, bool paragraph);
LoomBridgeAnswer loom_shown_copy(const uint8_t *_Nonnull text, size_t count, intptr_t start, intptr_t end, bool utf16);
typedef struct { LoomControlRect rect; double radius; uint64_t kind; } LoomSelectionMark;
typedef struct { LoomControlRect rect; double flush; } LoomSelectionLine;
bool loom_selection_lines(const LoomSelectionLine *_Nonnull lines, size_t count, double width, double join, double side, double top, double bottom, LoomControlRect *_Nonnull rects);
size_t loom_selection_marks(const LoomControlRect *_Nonnull rects, size_t count, double outer, double inner, LoomSelectionMark *_Nonnull output, size_t capacity);
double loom_selection_radius(double height);
LoomControlRect loom_selection_band(double baseline, double height, double descent, double leading);
uint8_t loom_text_menu_kind(bool text, bool hidden, bool local, bool parent, bool selectable);
#endif
