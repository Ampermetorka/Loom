#ifndef LOOM_SCREEN_FRAMES_H
#define LOOM_SCREEN_FRAMES_H
#include "loom_bridge.h"

double loom_frames_interval(double limit);
double loom_frames_ticks(double interval, double rate);
double loom_frames_rate(const double *_Nullable intervals, size_t count, double top);
double loom_frames_model_time(double host, double frame);
bool loom_frames_due(double last, double interval, double now, bool elapsed);
double loom_frames_duration(double last, double interval, double now, double vsync, double period, bool elapsed);

#endif
