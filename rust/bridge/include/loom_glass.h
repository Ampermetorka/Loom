#ifndef LOOM_GLASS_H
#define LOOM_GLASS_H

#include "loom_bridge.h"

#define LOOM_WAVE_STEPS 189
#define LOOM_WAVE_MOVE 0u
#define LOOM_WAVE_LINE 1u
#define LOOM_WAVE_CUBIC 3u
#define LOOM_WAVE_CLOSE 4u
#define LOOM_WAVE_SHADOW 5u
#define LOOM_WAVE_INK 6u

typedef struct { double rest, maximum, crests, amplitude, travel, disc; int64_t seed; bool seeded, flat, animated; } LoomWaveLook;
typedef struct { double level, time, width, height, first[4], last[4], place[6]; bool still, active; } LoomWaveStage;
typedef struct { double opacity; float points[6]; uint32_t kind; } LoomWaveStep;
typedef struct { double first[4], last[4], bar; size_t steps; bool moving; } LoomWaveDrawing;

LoomBridgeAnswer loom_wave_open(bool captured);
LoomWaveDrawing loom_wave_draw(uint64_t id, LoomWaveLook look, LoomWaveStage stage, LoomWaveStep *_Nonnull steps, size_t count);

LoomBridgeAnswer loom_glass_program(const uint64_t *_Nonnull words, size_t count,
                                    const uint8_t *_Nonnull pixels, size_t length);

uint32_t loom_glass_fit(const uint64_t *_Nonnull words, size_t count, double *_Nonnull output, size_t length);
LoomBridgeAnswer loom_glass_outline(const uint64_t *_Nonnull words, size_t count, double *_Nonnull output, size_t length);
LoomBridgeAnswer loom_glass_outline_mask(uint64_t outline, size_t width, size_t height);

#endif
