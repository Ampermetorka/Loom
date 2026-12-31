#ifndef LOOM_TOKENS_H
#define LOOM_TOKENS_H
#include "loom_scroll.h"

typedef struct { size_t location, length; } LoomTokenRange;

bool loom_token_forward(intptr_t previous, size_t start);
LoomTokenRange loom_token_character(bool forward, size_t start, size_t length, bool focused, size_t count);
double loom_token_line(double text, double width, double padding);
double loom_token_offset(LoomControlRect character, double padding, double from, double width, double line);
#endif
