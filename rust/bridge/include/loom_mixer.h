#ifndef LOOM_MIXER_H
#define LOOM_MIXER_H

#include "loom_bridge.h"

bool loom_page_audio(uint64_t session, bool changed, bool allowed, bool visible);
bool loom_mixer_clip(uint64_t ticket, const uint8_t *_Nullable bytes, size_t count);
size_t loom_mixer_sources(float *_Nullable places, size_t count);
bool loom_mixer_render(size_t source, void *_Nonnull samples, size_t count);

#endif
