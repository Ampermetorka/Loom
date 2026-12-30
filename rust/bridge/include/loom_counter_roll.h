#ifndef LOOM_COUNTER_ROLL_H
#define LOOM_COUNTER_ROLL_H

#include "loom_bridge.h"

typedef struct { size_t end; double x; uint8_t numeric, separator; } LoomRollPart;
typedef struct { double width, origin, last; } LoomRollLine;
typedef struct { LoomBridgeAnswer state; size_t bytes; double end; } LoomRollState;
typedef struct { size_t end; double x, advance, offset, scale, opacity; } LoomRollGlyph;

LoomRollState loom_counter_change(uint64_t id, const LoomRollPart *_Nonnull parts, size_t count, const uint8_t *_Nonnull text, size_t length, size_t split, LoomRollLine old, LoomRollLine next, bool reversed, double time);
size_t loom_counter_glyphs(uint64_t id, double time, LoomRollGlyph *_Nonnull glyphs, size_t count, uint8_t *_Nonnull text, size_t length);

#endif
