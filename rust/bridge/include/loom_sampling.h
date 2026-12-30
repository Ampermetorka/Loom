#ifndef LOOM_SAMPLING_H
#define LOOM_SAMPLING_H
#include "loom_bridge.h"

typedef struct { double start, duration, offset, cycle, total; } LoomSamplingClock;
typedef struct { double progress, elapsed; } LoomSamplingTime;
typedef struct { size_t from, to; double fraction, value; } LoomSamplingPart;

LoomSamplingClock loom_sampling_clock(double start, double duration, double offset, float repeats, bool reverse);
LoomSamplingTime loom_sampling_progress(LoomSamplingClock clock, double now);
bool loom_sampling_keys(double *_Nonnull keys, size_t count, bool supplied);
LoomSamplingPart loom_sampling_part(const double *_Nonnull keys, size_t count, bool ordered, const float *_Nonnull curves, size_t length,
                                   const double *_Nonnull values, size_t size, double progress);
void loom_sampling_played(double *_Nonnull values, size_t count, double limit);
#endif
