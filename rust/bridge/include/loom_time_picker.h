#ifndef LOOM_TIME_PICKER_H
#define LOOM_TIME_PICKER_H
#include "loom_scroll.h"
#include "loom_vectors.h"

typedef struct { double fontSize, weight, paddingX, paddingY, radius; } LoomTimeMetrics;
typedef struct { LoomControlRect first, second; } LoomTimeSeparators;
typedef struct { LoomControlRect hours, minutes, seconds; LoomTimeSeparators separators; } LoomTimeFrames;

LoomTimeMetrics loom_time_metrics(void);
LoomTimeFrames loom_time_frames(LoomVectorPoint size, LoomVectorPoint colon, LoomVectorPoint hours, LoomVectorPoint minutes, LoomVectorPoint seconds, bool hasSeconds);
#endif
