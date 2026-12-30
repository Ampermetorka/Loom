#import <stdbool.h>
#import <stddef.h>
#import <stdint.h>

NS_ASSUME_NONNULL_BEGIN

typedef struct { uint64_t id; size_t length; uint32_t state; uint32_t reason; } LoomRustAnswer;

bool LoomRustRead(uint64_t id, uint8_t *buffer, size_t length);
bool LoomRustFree(uint64_t id);
LoomRustAnswer LoomRustMotion(uint64_t page);
LoomRustAnswer LoomRustSceneCall(uint64_t page, const uint8_t *data, size_t length);
double LoomRustSceneFixed(uint64_t page, double now);
LoomRustAnswer LoomRustScenePointer(uint64_t page, uint32_t phase, double x, double y);
double LoomRustSceneClock(uint64_t page, bool tick);
LoomRustAnswer LoomRustAdvance(uint64_t page, const uint8_t *commands, size_t length);

NS_ASSUME_NONNULL_END
