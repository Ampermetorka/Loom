#import "loom_bridge.h"

NS_ASSUME_NONNULL_BEGIN

typedef struct { double time, tick, fixed; } LoomSceneClock;

LoomBridgeAnswer LoomRustSceneCall(uint64_t page, const uint8_t *data, size_t length);
LoomSceneClock LoomRustSceneClock(uint64_t page, bool takesTick, double now);

NS_ASSUME_NONNULL_END
