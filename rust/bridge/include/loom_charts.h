#ifndef LOOM_CHARTS_H
#define LOOM_CHARTS_H

#include "loom_bridge.h"

typedef struct { size_t first, end; } LoomChartRun;
typedef struct { double x, y; } LoomChartPoint;
typedef struct { double width, height, scale, lower, upper, bottom, top, right_bottom, right_top; size_t hovered; uint32_t kind; bool highlights, preview; } LoomChartFrame;

LoomBridgeAnswer loom_charts_series(const double *_Nonnull values, size_t count);
LoomBridgeAnswer loom_charts_data(const double *_Nonnull x, size_t count, const uint64_t *_Nonnull series, size_t series_count);
size_t loom_charts_runs(const double *_Nonnull x, size_t length, size_t first, size_t end, double lower, double upper, size_t columns, LoomChartRun *_Nonnull runs, size_t capacity);
size_t loom_charts_samples(const double *_Nonnull y, size_t length, const LoomChartRun *_Nonnull runs, size_t count, bool endpoints, size_t *_Nonnull samples, size_t capacity);
uint32_t loom_charts_limits(uint64_t data, uint32_t kind, size_t first, size_t end, bool dual_axis, const double *_Nonnull weights, size_t count, double *_Nonnull limits, size_t length);
LoomBridgeAnswer loom_charts_layout(void);
uint32_t loom_charts_plot(uint64_t layout, uint64_t data, LoomChartFrame frame, const double *_Nonnull weights, size_t count, void *_Nonnull output, size_t length);
LoomChartPoint loom_charts_next(uint64_t layout, const double *_Nonnull weights, size_t count, void *_Nonnull output, size_t length);
uint32_t loom_charts_buckets(uint64_t data, size_t first, size_t end, size_t buckets, double step, const double *_Nonnull weights, size_t count, double *_Nonnull numbers, size_t length);
uint32_t loom_charts_bands(uint64_t data, size_t first, size_t end, size_t buckets, bool normalized, const double *_Nonnull weights, size_t count, double *_Nonnull bands, size_t length);
uint32_t loom_charts_spreads(uint64_t series, size_t first, size_t end, size_t size, LoomChartPoint *_Nonnull spreads, size_t length);

#endif
