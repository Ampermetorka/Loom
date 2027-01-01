#ifndef LOOM_PAINTING_H
#define LOOM_PAINTING_H
#include "loom_scroll.h"

typedef struct { uint64_t kind; double x, y, ax, ay, bx, by; } LoomInkPathStep;
size_t loom_ink_selection(const LoomControlRect *_Nonnull rects, size_t count, double outer, double inner, double overhang, LoomInkPathStep *_Nonnull output, size_t capacity);


#endif
