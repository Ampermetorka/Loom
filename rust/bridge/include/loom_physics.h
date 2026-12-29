#ifndef LOOM_PHYSICS_H
#define LOOM_PHYSICS_H

#include "loom_bridge.h"
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

enum {
    LOOM_PHYSICS_OK = 0,
    LOOM_PHYSICS_ERR_INVALID_ARGS = -1,
    LOOM_PHYSICS_ERR_INVALID_HANDLE = -2,
    LOOM_PHYSICS_ERR_BUFFER_TOO_SMALL = -3,
    LOOM_PHYSICS_ERR_PROTOCOL = -4,
    LOOM_PHYSICS_ERR_PANIC = -5
};

#include <stdbool.h>

typedef struct {
    intptr_t maxBodies;
    intptr_t maxJoints;
    intptr_t maxTriangles;
    intptr_t maxHullPoints;
    float maxExtent;
    float maxRestitution;
    intptr_t maxEventsPerStep;
    double stepBudgetMs;
    intptr_t watchdogSteps;
} LoomPhysics3DSettingsLimits;

typedef struct {
    float acceleration[3];
    float contactHertz;
    float contactDampingRatio;
    float jointHertz;
    float jointDampingRatio;
    float contactPushMaxVelocity;
    float restitutionThreshold;
    float maxLinearSpeed;
    float sleepThreshold;
    float timeToSleep;
    bool enableSleep;
    bool enableContinuous;
    intptr_t workers;
    intptr_t parallelSolveBundles;
    LoomPhysics3DSettingsLimits limits;
} LoomPhysics3DSettings;

LoomPhysics3DSettingsLimits loom_physics_limits(uint8_t trust);
bool loom_physics_same_limits(LoomPhysics3DSettingsLimits a, LoomPhysics3DSettingsLimits b);
LoomPhysics3DSettings loom_physics_defaults(void);
LoomPhysics3DSettings loom_physics_validated(LoomPhysics3DSettings settings);

typedef struct {
    double pairs, collide, solve, finalize, continuous, sleep, total;
} LoomPhysicsProfile;

typedef struct {
    size_t bodies, awake, joints, contacts, touching, steps;
    uint8_t sleeping;
    LoomPhysicsProfile profile;
} LoomPhysicsCounts;

typedef struct {
    size_t start, count, stride;
} LoomPhysicsTable;

typedef struct {
    LoomPhysicsCounts counts;
    size_t message;
    LoomPhysicsTable bodies, shapes, joints;
    size_t events, touching;
} LoomPhysicsSnapshot;

typedef struct {
    float elapsed;
    intptr_t substeps;
    double measurement, budget;
    size_t limit, over;
    bool enabled, sleeping, tick;
} LoomPhysicsFrameRequest;

typedef struct {
    LoomPhysicsSnapshot snapshot;
    size_t length, over;
    bool paused;
} LoomPhysicsFrameResult;

LoomPhysicsFrameResult loom_physics_refresh(uint64_t id, const uint8_t *input, size_t count, LoomPhysicsFrameRequest request, uint8_t *output, size_t capacity);

typedef struct {
    float position[3], rotation[4], size[3], direction[3];
    uint32_t mask;
    uint8_t kind;
} LoomPhysicsCast;
typedef struct {
    int32_t shape, body;
    float point[3], normal[3], fraction;
    bool valid;
} LoomPhysicsHit;
LoomPhysicsHit loom_physics_cast(uint64_t id, LoomPhysicsCast query);
LoomBridgeAnswer loom_physics_overlap(uint64_t id, LoomPhysicsCast query);

uint64_t loom_physics_start(LoomPhysics3DSettings settings);
void loom_physics_configure(uint64_t id, LoomPhysics3DSettings settings);
LoomBridgeAnswer loom_physics_scene(uint64_t id, uint8_t kind, uint32_t count, float size, float extra, uint64_t seed);
bool loom_physics_scene_ids(uint64_t id, int32_t *out, size_t count);
bool loom_physics_height_ranges(size_t columns, size_t rows, float step, const float *input, size_t count, float *pairs, size_t length);

uint64_t loom_physics_world_create(const uint8_t *def_ptr, size_t def_len);
int32_t loom_physics_world_destroy(uint64_t handle);
int32_t loom_physics_world_exec(
    uint64_t handle,
    const uint8_t *in_ptr,
    size_t in_len,
    uint8_t *out_ptr,
    size_t out_cap,
    size_t *out_len
);
size_t loom_physics_world_update(
    uint64_t handle,
    const uint8_t *in_ptr,
    size_t in_len,
    uint8_t *previous_snapshot,
    size_t capacity
);
int32_t loom_physics_world_read_out(
    uint64_t handle,
    uint8_t *out_ptr,
    size_t out_cap,
    size_t *out_len
);

uint64_t loom_physics_deformable_create(
    const uint8_t *in_ptr,
    size_t in_len,
    uint8_t *out_ptr,
    size_t out_cap,
    size_t *out_len
);
int32_t loom_physics_deformable_destroy(uint64_t handle);
int32_t loom_physics_deformable_exec(
    uint64_t handle,
    const uint8_t *in_ptr,
    size_t in_len,
    uint8_t *out_ptr,
    size_t out_cap,
    size_t *out_len
);
int32_t loom_physics_deformable_read_out(
    uint64_t handle,
    uint8_t *out_ptr,
    size_t out_cap,
    size_t *out_len
);

int32_t loom_physics_stateless_exec(
    const uint8_t *in_ptr,
    size_t in_len,
    uint8_t *out_ptr,
    size_t out_cap,
    size_t *out_len
);

#ifdef __cplusplus
}
#endif

#endif
