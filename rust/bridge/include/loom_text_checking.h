#ifndef LOOM_TEXT_CHECKING_H
#define LOOM_TEXT_CHECKING_H

#include "loom_bridge.h"

typedef struct { intptr_t location, length; } LoomCheckingRange;
typedef struct { size_t count; bool skips, marked; LoomCheckingRange skipped, next; } LoomCheckingFlags;
typedef struct { intptr_t state; LoomCheckingRange spelling; } LoomCheckingMark;
typedef struct { double y, size; size_t count; } LoomCheckingDots;

LoomCheckingRange loom_checking_clamp(LoomCheckingRange range, intptr_t length);
LoomCheckingRange loom_checking_record(uint64_t editor, bool waits, LoomCheckingRange pending, LoomCheckingRange edited, intptr_t delta, intptr_t length);
bool loom_checking_rechecks(LoomCheckingRange skipped, LoomCheckingRange selection);
LoomCheckingFlags loom_checking_classify(uint64_t editor, LoomCheckingRange scope, intptr_t *_Nonnull rows, size_t count, bool typing, intptr_t caret, intptr_t length, LoomCheckingRange selection);
LoomCheckingMark loom_checking_mark(uint64_t editor, intptr_t index);
LoomBridgeAnswer loom_editor_spelling_frames(uint64_t editor, double x, double y);
LoomCheckingDots loom_checking_dots(double line_min_y, double line_max_y, double baseline, double min_x, double max_x, double inset,
                                    double origin_y, double *_Nullable places, size_t count);
uint32_t loom_typing_kinds(bool quote, bool separator, bool quotes, bool dashes, bool corrections, bool replacements);
size_t loom_typing_plan(const intptr_t *_Nonnull rows, size_t count, intptr_t caret, intptr_t typed, size_t *_Nonnull order);
typedef struct { LoomBridgeAnswer token; size_t start, length; } LoomEditorProposal;
LoomEditorProposal loom_editor_completed_word(uint64_t editor, size_t caret, bool typed);
bool loom_editor_correction(uint64_t editor, uint64_t token, size_t caret, size_t start, size_t length);
intptr_t loom_typing_caret(intptr_t caret, const intptr_t *_Nonnull rows, size_t count, intptr_t length, uint64_t editor, uint64_t token);
LoomBridgeAnswer loom_typing_substitutions(const uint16_t *_Nonnull letters, size_t count, size_t shift, bool quotes, bool dashes,
                                           const uint16_t *_Nonnull marks, size_t marks_count);

#endif
