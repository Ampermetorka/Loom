#ifndef LOOM_MARKDOWN_H
#define LOOM_MARKDOWN_H

#include "loom_bridge.h"

#define LOOM_MARKDOWN_BOLD 1u
#define LOOM_MARKDOWN_UNICODE_17 2u
#define LOOM_MARKDOWN_UNICODE_15 4u

uint32_t loom_markdown_parse(uint64_t options, const char *_Nonnull text, size_t length, uint8_t *_Nonnull output, size_t capacity);
uint32_t loom_markdown_runs(uint64_t keep_brackets, const char *_Nonnull text, size_t length, uint8_t *_Nonnull output, size_t capacity);
LoomBridgeAnswer loom_markdown_rich(uint64_t options, const char *_Nonnull text, size_t length);
LoomBridgeAnswer loom_spans_parse(uint64_t options, const uint8_t *_Nonnull spans, size_t length);

#endif
