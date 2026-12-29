#ifndef LOOM_NAV_GRID_H
#define LOOM_NAV_GRID_H

#include "loom_bridge.h"

typedef struct {
    float origin_x, origin_z, size_x, size_z, cell;
    int64_t max_cells, shape_cells, columns, rows;
    uint32_t state;
} LoomNavFrame;

typedef struct { float from_x, from_z, to_x, to_z, radius; } LoomNavSegment;

typedef struct {
    int64_t work, expanded, version, updated, ignored;
    size_t count;
    float x, z, to_x, to_z;
    bool is_true;
    uint32_t state;
} LoomNavAnswer;

LoomBridgeAnswer loom_nav_grid_new(LoomNavFrame frame);
LoomNavFrame loom_nav_grid_frame(uint64_t id);
LoomNavAnswer loom_nav_grid_update(uint64_t id, const float *_Nonnull shapes, size_t length, size_t blocked);
LoomBridgeAnswer loom_nav_grid_shapes(uint64_t id, bool open);
LoomNavAnswer loom_nav_grid_path(uint64_t id, LoomNavSegment segment, int64_t expanded, int64_t smoothing);
uint32_t loom_nav_grid_points(uint64_t id, float *_Nonnull points, size_t length);
LoomNavAnswer loom_nav_grid_reachable(uint64_t id, LoomNavSegment segment);
LoomNavAnswer loom_nav_grid_nearest_free(uint64_t id, float x, float z, float radius);

#endif
