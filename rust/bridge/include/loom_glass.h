#ifndef LOOM_GLASS_H
#define LOOM_GLASS_H

#include "loom_bridge.h"

typedef struct { bool enabled, recycle, hostChanged; } LoomGlassGroupUpdate;
LoomGlassGroupUpdate loom_glass_group_update(double existing, bool present, double spacing, bool factory, bool host);

#endif
