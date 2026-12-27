#ifndef LOOM_ACCESS_H
#define LOOM_ACCESS_H
#include "loom_bridge.h"
typedef struct { bool press, adjust, edit; } LoomAccessActions;
typedef struct { bool adjust, tap, press, labelled, checkmark; } LoomAccessTraits;
uint8_t loom_access_named(const uint8_t *_Nonnull name, size_t length);
uint8_t loom_access_role(uint8_t kind, LoomAccessTraits traits);
uint8_t loom_access_text(bool actions, bool parentPress, bool press, bool links, bool single);
LoomAccessActions loom_access_actions(uint8_t kind, bool disabled, bool interactive, bool slider, bool press, bool link, bool adjust);
uint8_t loom_access_part(uint8_t kind, bool hidden, bool sensitive, bool reads, bool owns, bool native, bool scroll, bool pager);
double loom_access_distance(double start, double end, double low, double high);
#endif
