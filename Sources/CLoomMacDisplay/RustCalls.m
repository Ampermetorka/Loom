#import <Foundation/Foundation.h>
#import "LoomRustCalls.h"

extern LoomBridgeAnswer loom_page_scene_call(uint64_t,const uint8_t *,size_t) __attribute__((weak_import));
extern LoomSceneClock loom_page_scene_clock(uint64_t, bool, double) __attribute__((weak_import));

static const LoomBridgeAnswer missing = {0, 0, 3};

LoomBridgeAnswer LoomRustSceneCall(uint64_t page, const uint8_t *data, size_t length) { return loom_page_scene_call ? loom_page_scene_call(page,data,length) : missing; }
LoomSceneClock LoomRustSceneClock(uint64_t page, bool takesTick, double now) { return loom_page_scene_clock ? loom_page_scene_clock(page,takesTick,now) : (LoomSceneClock){0}; }
