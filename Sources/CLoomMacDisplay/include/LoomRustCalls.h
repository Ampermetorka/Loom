#import <stdbool.h>
#import <stddef.h>
#import <stdint.h>

NS_ASSUME_NONNULL_BEGIN

typedef struct { uint64_t id; size_t length; uint32_t state; uint32_t reason; } LoomRustAnswer;
typedef struct { double time, tick, fixed; } LoomSceneClock;

bool LoomRustRead(uint64_t id, uint8_t *buffer, size_t length);
bool LoomRustFree(uint64_t id);
LoomRustAnswer LoomRustMotion(uint64_t page);
LoomRustAnswer LoomRustSceneCall(uint64_t page, const uint8_t *data, size_t length);
LoomRustAnswer LoomRustScenePointer(uint64_t page, uint32_t phase, double x, double y);
LoomSceneClock LoomRustSceneClock(uint64_t page, bool takesTick, double now);
LoomRustAnswer LoomRustAdvance(uint64_t page, const uint8_t *commands, size_t length);

NS_ASSUME_NONNULL_END
