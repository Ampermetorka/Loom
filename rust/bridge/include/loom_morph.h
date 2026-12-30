#ifndef LOOM_MORPH_H
#define LOOM_MORPH_H

#include "loom_bridge.h"

typedef struct {
    float px, py, pz, u, nx, ny, nz, v;
    float w0, w1, w2, w3;
    uint16_t j0, j1, j2, j3;
    uint32_t pad0, pad1;
} LoomModelVertex3D;

bool loom_mesh_vertices(uint64_t id, size_t index, LoomModelVertex3D *_Nonnull output, size_t length);
uint32_t loom_morph_apply(uint64_t model, size_t mesh, const float *_Nonnull weights, size_t count,
                          const LoomModelVertex3D *_Nonnull base, LoomModelVertex3D *_Nonnull output, size_t vertices);

#endif
