#import <QuartzCore/QuartzCore.h>

NS_ASSUME_NONNULL_BEGIN

@class LoomMacDisplay;

@interface LoomSceneStore : NSObject
- (BOOL)keep:(uint64_t)identifier shape:(const double *)shape bytes:(const uint8_t *)bytes length:(size_t)length;
- (void)forget:(uint64_t)identifier;
@end

@interface LoomSceneLayer : CAMetalLayer
@property (class, nonatomic) CFTimeInterval coveredDelay;
@property (nonatomic, weak, nullable) LoomMacDisplay *owner;
@property (nonatomic) BOOL isCovered;
@property (nonatomic, readonly) NSUInteger targetCount;
+ (BOOL)hasPipelines:(uint64_t)wanted text:(const uint8_t *)text length:(size_t)length display:(nullable LoomMacDisplay *)display;
+ (BOOL)hasProgram:(uint64_t)identifier text:(const uint8_t *)text length:(size_t)length display:(nullable LoomMacDisplay *)display;
+ (NSArray<CALayer *> *)stillsUnder:(NSArray<CALayer *> *)roots NS_SWIFT_NAME(stills(under:));
- (BOOL)takesFrame;
- (BOOL)draw:(const uint64_t *)words count:(size_t)count bytes:(const uint8_t *)bytes length:(size_t)length store:(LoomSceneStore *)store;
@end

NS_ASSUME_NONNULL_END
