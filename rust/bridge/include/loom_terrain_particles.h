#ifndef LOOM_TERRAIN_PARTICLES_H
#define LOOM_TERRAIN_PARTICLES_H

#include "loom_bridge.h"
#include "loom_scroll.h"

typedef struct { double center, reach, middle, rest; } LoomMaskBand;
LoomMaskBand loom_mask_sample(const char *_Nonnull name, size_t count, double width, double time, double band, double alpha, double period);
typedef struct { double left, top, right, bottom, alpha; } LoomMaskStrip;
size_t loom_mask_strips(LoomMaskBand band, LoomMaskStrip bounds, double scale, double by, double from,
                        LoomMaskStrip *_Nonnull out, size_t capacity);
double loom_mask_alpha(LoomMaskBand band, double x);

typedef struct { uint64_t generation; bool revealed, windowFrozen, faded; } LoomDustPlayback;
typedef struct { LoomDustPlayback state; double duration, until; float opacity; uint8_t kind; } LoomDustDecision;
typedef struct { LoomControlRect rect; double radius, falloff; float rate; } LoomDustEmitter;
typedef struct { double x, y, width, height, births; uint64_t stream; double from, until; } LoomDustWord;
typedef struct { double offset, local; bool frozen; } LoomDustClock;
typedef struct { uint64_t made; size_t count; bool filled, changed; } LoomDustUpdate;
LoomDustClock loom_dust_clock(LoomDustClock state, double now, bool frozen);
LoomDustEmitter loom_dust_emitter(double width, double height);
double loom_dust_births(double width, double height, double density, double cap, double lifetime);
double loom_dust_twinkle(double age);
bool loom_dust_frozen(LoomDustPlayback state);
LoomDustDecision loom_dust_change(LoomDustPlayback state, uint8_t action, bool value, bool animated, uint64_t generation);
LoomDustUpdate loom_dust_words(LoomDustUpdate state, const LoomDustWord *_Nullable words, size_t count,
                                const LoomControlRect *_Nullable rects, size_t length, double rate, LoomDustClock clock,
                                LoomDustWord *_Nullable out, size_t capacity);

typedef struct { double x, y, width, height; } LoomParticleArea;
typedef struct { double birth_rate, lifetime, lifetime_range; } LoomParticleCellRates;
typedef struct { double birth_rate, span; } LoomParticleRate;
typedef struct { double time, red, green, blue, alpha; } LoomParticleKeyframe;
typedef struct { bool found, has_speed; LoomParticleKeyframe start, speed; } LoomParticleFade;

LoomParticleArea loom_particle_area(double width, double height, double x, double y, double w, double h);
double loom_particle_radians(double degrees);
typedef struct { double rate; size_t count; float strength; } LoomSpriteEmitter;
typedef struct { double rate; bool changed, reset; } LoomSpriteChange;
LoomSpriteEmitter loom_sprite_emitter(double rate, double life, size_t count, size_t limit, double strength);
LoomSpriteChange loom_sprite_change(bool playing, bool next, size_t count, double requested, bool archive, double rate);

double loom_particle_duration(double value);
uint32_t loom_particle_clamp_cells(const LoomParticleCellRates *_Nonnull input, size_t count, double max_duration,
                                   bool has_max_life, double max_life, LoomParticleCellRates *_Nonnull output);
double loom_particle_cell_rate_scale(const LoomParticleRate *_Nonnull input, size_t count, double limit);
uint32_t loom_particle_keyframes(const LoomParticleKeyframe *_Nonnull input, size_t count, bool has_times,
                                 LoomParticleKeyframe *_Nonnull output);
LoomParticleFade loom_particle_fade(const LoomParticleKeyframe *_Nonnull input, size_t count, double lifetime);

typedef struct {
    float x;
    float y;
    float z;
} LoomRigVector;

typedef struct {
    float x;
    float y;
    float z;
    float w;
} LoomRigQuaternion;

typedef struct {
    LoomRigVector translation;
    LoomRigQuaternion rotation;
    LoomRigVector scale;
} LoomRigPose;

#endif
