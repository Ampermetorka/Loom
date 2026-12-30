#ifndef LOOM_CHARTS_H
#define LOOM_CHARTS_H

#include "loom_bridge.h"

typedef struct { double x, y; } LoomChartPoint;

LoomChartPoint loom_charts_range(double lower, double upper, double least);

#endif
