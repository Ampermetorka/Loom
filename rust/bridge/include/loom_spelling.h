#ifndef LOOM_SPELLING_H
#define LOOM_SPELLING_H

#include "loom_bridge.h"

typedef struct {
    size_t revision, start, end;
    bool waiting, changed, pending, tracked, settled;
} LoomPageSpelling;

LoomPageSpelling loom_page_spell(uint64_t page, uint64_t speller, size_t revision, bool waits, bool focused, bool lookup, size_t offset);
LoomBridgeAnswer loom_spelling_check(uint64_t speller, const uint16_t *_Nonnull text, size_t length, size_t start, size_t end, size_t caret, size_t most, uint64_t longest_ns,
                                     bool waits, uint64_t place);
LoomBridgeAnswer loom_spelling_suggestions(uint64_t speller, const uint16_t *_Nonnull word, size_t length, size_t limit, bool accepts, bool keeps, uint64_t place);

#endif
