#ifndef LOOM_SAMPLING_H
#define LOOM_SAMPLING_H
#include "loom_bridge.h"

typedef struct { size_t from, to; double fraction, value; } LoomSamplingPart;

LoomSamplingPart loom_sampling_part(const double *_Nonnull keys, size_t count, bool ordered, const float *_Nonnull curves, size_t length,
                                   const double *_Nonnull values, size_t size, double progress);
#endif
