#ifndef LOOM_PAINTING_H
#define LOOM_PAINTING_H
#include "loom_scroll.h"
#include "loom_sampling.h"
#include "loom_gradient.h"
#include "loom_wallpaper.h"

typedef struct {
    size_t name;
    double scale, duration, blur;
    uint32_t curve;
    bool hasScale, hasDuration, hasBlur, sinks, lifts, immediate;
} LoomTransitionSide;
LoomTransitionSide loom_transition_side(const char *_Nonnull text, size_t count);

typedef struct { uint64_t kind; double x, y, ax, ay, bx, by; } LoomInkPathStep;
size_t loom_ink_selection(const LoomControlRect *_Nonnull rects, size_t count, double radius, LoomInkPathStep *_Nonnull output, size_t capacity);


#endif
