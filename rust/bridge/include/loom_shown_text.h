#ifndef LOOM_SHOWN_TEXT_H
#define LOOM_SHOWN_TEXT_H
#include "loom_bridge.h"
typedef struct { intptr_t start, end; } LoomShownRange;
bool loom_shown_holds(intptr_t start, intptr_t length, intptr_t limit);
LoomShownRange loom_shown_range(const uint8_t *_Nonnull text, size_t count, intptr_t offset, bool utf16, bool paragraph);
LoomBridgeAnswer loom_shown_copy(const uint8_t *_Nonnull text, size_t count, intptr_t start, intptr_t end, bool utf16);
LoomBridgeAnswer loom_shown_matches(const uint8_t *_Nonnull text, size_t count, const uint8_t *_Nonnull query, size_t length);
#endif
