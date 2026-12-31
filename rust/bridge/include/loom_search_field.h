#ifndef LOOM_SEARCH_FIELD_H
#define LOOM_SEARCH_FIELD_H
#include "loom_scroll.h"

typedef struct { size_t location, length, head; intptr_t anchor, moving; } LoomSearchMove;

uint8_t loom_search_step(const uint8_t *text, size_t count);
LoomSearchMove loom_search_move(size_t start, size_t length, intptr_t anchor, bool forward, bool extending, intptr_t neighbor);
#endif
