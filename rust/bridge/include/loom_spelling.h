#ifndef LOOM_SPELLING_H
#define LOOM_SPELLING_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_spelling_open(const uint8_t *_Nonnull affixes, size_t affixes_length, const uint8_t *_Nonnull words, size_t words_length);
LoomBridgeAnswer loom_spelling_check(uint64_t speller, const uint16_t *_Nonnull text, size_t length, size_t start, size_t end, size_t caret, size_t most, uint64_t longest_ns,
                                     bool waits, uint64_t place);
LoomBridgeAnswer loom_spelling_suggestions(uint64_t speller, const uint16_t *_Nonnull word, size_t length, size_t limit, bool accepts, bool keeps, uint64_t place);

#endif
