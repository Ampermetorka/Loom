#import "CLoomMacDisplay.h"
#import "LoomSceneLayer.h"
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>

enum { mostPipelines = 64, mostPrograms = 32, strip = 8, mostSlots = 19, mostPlaces = 8, mostDrawables = 3, screenSlot = 0, noSlot = 0xff, longestSide = 16384 };

typedef struct { NSUInteger formats[3], samples, records[9], pictures[2], stepped; } PipelineRow;
typedef struct { size_t size, count; } Records;

static id<MTLDevice> gpu;
static id<MTLCommandQueue> queue;
static id<MTLRenderPipelineState> pipelines[mostPipelines];
static PipelineRow rows[mostPipelines];
static uint64_t built, asked;
static id<MTLLibrary> library;
static NSArray<NSString *> *table;

@interface LoomSceneProgram : NSObject {
@public
    id<MTLRenderPipelineState> pipeline;
    PipelineRow row;
    NSUInteger place;
    CFTimeInterval usedAt;
    BOOL isBuilt;
}
@end
@implementation LoomSceneProgram
@end

static NSMutableDictionary<NSNumber *, LoomSceneProgram *> *programs;
static NSHashTable<LoomMacDisplay *> *waiting;
static dispatch_queue_t builder;
static CFTimeInterval coveredDelay = 3;

@interface LoomSceneMesh : NSObject {
@public
    id<MTLBuffer> buffer;
    size_t corner, start, count;
}
@end
@implementation LoomSceneMesh
@end

@implementation LoomSceneStore {
    NSMutableDictionary<NSNumber *, id> *_kept;
}

- (instancetype)init {
    if ((self = [super init])) _kept = [NSMutableDictionary new];
    return self;
}

- (BOOL)keep:(uint64_t)identifier shape:(const double *)shape bytes:(const uint8_t *)bytes length:(size_t)length {
    size_t part[5];
    for (int i = 0; i < 5; i++) {
        if (!(shape[i] >= 0 && shape[i] <= UINT32_MAX)) return NO;
        part[i] = (size_t)shape[i];
    }
    id kept = part[0] ? [self picture:part bytes:bytes length:length] : [self mesh:part bytes:bytes length:length];
    if (kept) _kept[@(identifier)] = kept;
    return kept != nil;
}

- (LoomSceneMesh *)mesh:(const size_t *)part bytes:(const uint8_t *)bytes length:(size_t)length {
    size_t corner = part[1], corners = part[2], count = part[3], start = corner * corners;
    if (!corner || corner > 256 || !corners || !count || length != start + count * 4) return nil;
    for (size_t i = 0; i < count; i++) {
        uint32_t index;
        memcpy(&index, bytes + start + i * 4, 4);
        if (index >= corners) return nil;
    }
    LoomSceneMesh *mesh = [LoomSceneMesh new];
    mesh->buffer = [gpu newBufferWithBytes:bytes length:length options:MTLResourceStorageModeShared];
    mesh->corner = corner;
    mesh->start = start;
    mesh->count = count;
    return mesh->buffer ? mesh : nil;
}

- (id<MTLTexture>)picture:(const size_t *)part bytes:(const uint8_t *)bytes length:(size_t)length {
    size_t format = part[0], width = part[1], height = part[2], layers = part[3], levels = part[4], layer = 0;
    size_t pixel = format == MTLPixelFormatR8Unorm ? 1 : 4;
    if (format != MTLPixelFormatRGBA8Unorm && format != MTLPixelFormatR8Unorm && format != MTLPixelFormatR32Float) return nil;
    if (!width || !height || MAX(width, height) > longestSide || !layers || layers > 2048) return nil;
    if (!levels || levels > 15 || !(MAX(width, height) >> (levels - 1))) return nil;
    for (size_t i = 0; i < levels; i++) layer += MAX(width >> i, 1) * MAX(height >> i, 1) * pixel;
    if (length != layer * layers) return nil;
    MTLTextureDescriptor *plan = [MTLTextureDescriptor new];
    plan.textureType = layers > 1 ? MTLTextureType2DArray : MTLTextureType2D;
    plan.pixelFormat = (MTLPixelFormat)format;
    plan.width = width;
    plan.height = height;
    plan.arrayLength = layers;
    plan.mipmapLevelCount = levels;
    id<MTLTexture> picture = [gpu newTextureWithDescriptor:plan];
    for (size_t i = 0; i < layers; i++) {
        for (size_t level = 0; level < levels; level++) {
            size_t w = MAX(width >> level, 1), h = MAX(height >> level, 1);
            [picture replaceRegion:MTLRegionMake2D(0, 0, w, h) mipmapLevel:level slice:i withBytes:bytes bytesPerRow:w * pixel bytesPerImage:0];
            bytes += w * h * pixel;
        }
    }
    return picture;
}

- (void)forget:(uint64_t)identifier { [_kept removeObjectForKey:@(identifier)]; }

- (LoomSceneMesh *)meshOf:(uint64_t)identifier {
    id kept = _kept[@(identifier)];
    return [kept isKindOfClass:LoomSceneMesh.class] ? kept : nil;
}

- (id<MTLTexture>)pictureOf:(uint64_t)identifier decoded:(BOOL)isDecoded {
    id kept = _kept[@(identifier)];
    if (!kept || [kept isKindOfClass:LoomSceneMesh.class]) return nil;
    id<MTLTexture> picture = kept;
    if (!isDecoded) return picture;
    return picture.pixelFormat == MTLPixelFormatRGBA8Unorm ? [picture newTextureViewWithPixelFormat:MTLPixelFormatRGBA8Unorm_sRGB] : nil;
}

@end

static id<MTLRenderPipelineState> pipelineOf(id<MTLLibrary> own, NSArray<NSString *> *names, PipelineRow *row) {
    if (names.count != 22) return nil;
    MTLRenderPipelineDescriptor *plan = [MTLRenderPipelineDescriptor new];
    plan.vertexFunction = [own newFunctionWithName:names[0]] ?: [library newFunctionWithName:names[0]];
    if (![names[1] isEqual:@"-"]) plan.fragmentFunction = [own newFunctionWithName:names[1]];
    if (!plan.fragmentFunction && ![names[1] isEqual:@"-"]) return nil;
    NSUInteger part[20];
    for (int i = 0; i < 20; i++) part[i] = (NSUInteger)names[i + 2].integerValue;
    memcpy(row->formats, part, sizeof row->formats);
    row->samples = part[3];
    memcpy(row->records, part + 8, sizeof row->records);
    memcpy(row->pictures, part + 17, sizeof row->pictures);
    row->stepped = part[19];
    plan.depthAttachmentPixelFormat = (MTLPixelFormat)part[2];
    plan.rasterSampleCount = part[3];
    for (int i = 0; i < 2; i++) plan.colorAttachments[i].pixelFormat = (MTLPixelFormat)part[i];
    MTLRenderPipelineColorAttachmentDescriptor *color = plan.colorAttachments[0];
    color.blendingEnabled = !(part[4] == 1 && part[5] == 0 && part[6] == 1 && part[7] == 0);
    color.sourceRGBBlendFactor = (MTLBlendFactor)part[4];
    color.destinationRGBBlendFactor = (MTLBlendFactor)part[5];
    color.sourceAlphaBlendFactor = (MTLBlendFactor)part[6];
    color.destinationAlphaBlendFactor = (MTLBlendFactor)part[7];
    NSError *error;
    id<MTLRenderPipelineState> made = plan.vertexFunction ? [library.device newRenderPipelineStateWithDescriptor:plan error:&error] : nil;
    if (!made) NSLog(@"A scene pipeline is missing: %@ %@", names[0], error);
    return made;
}

static void build(uint64_t wanted, NSString *text, void (^done)(id<MTLDevice>, NSArray *, NSData *)) {
    if (!table) {
        NSRange gap = [text rangeOfString:@"\n\n"];
        if (!gap.length) gap = (NSRange){text.length, 0};
        table = [[text substringToIndex:gap.location] componentsSeparatedByString:@"\n"];
        NSError *error;
        library = [MTLCreateSystemDefaultDevice() newLibraryWithSource:[text substringFromIndex:NSMaxRange(gap)] options:nil error:&error];
        if (!library) NSLog(@"The shaders of scenes are missing: %@", error);
    }
    NSMutableArray *made = [NSMutableArray new];
    NSMutableData *needs = [NSMutableData dataWithLength:mostPipelines * sizeof(PipelineRow)];
    for (NSUInteger i = 0; i < mostPipelines; i++) {
        id pipeline = nil;
        if (library && (wanted >> i & 1) && i < table.count) {
            pipeline = pipelineOf(library, [table[i] componentsSeparatedByString:@" "], (PipelineRow *)needs.mutableBytes + i);
        }
        [made addObject:pipeline ?: NSNull.null];
    }
    done(library.device, made, needs);
}

static void buildProgram(LoomSceneProgram *program, NSString *text) {
    NSRange end = [text rangeOfString:@"\n"];
    NSArray<NSString *> *head = end.length ? [[text substringToIndex:end.location] componentsSeparatedByString:@" "] : nil;
    if (head.count != 3 || (NSUInteger)head[0].integerValue >= table.count) return;
    program->place = (NSUInteger)head[0].integerValue;
    NSError *error;
    id<MTLLibrary> own = [library.device newLibraryWithSource:[text substringFromIndex:NSMaxRange(end)] options:nil error:&error];
    if (!own) {
        NSLog(@"The shaders of a document are missing: %@", error);
        return;
    }
    NSMutableArray<NSString *> *cells = [[table[program->place] componentsSeparatedByString:@" "] mutableCopy];
    [cells replaceObjectsInRange:NSMakeRange(0, 2) withObjectsFromArray:[head subarrayWithRange:NSMakeRange(1, 2)]];
    program->pipeline = pipelineOf(own, cells, &program->row);
}

static void wake(void) {
    NSArray<LoomMacDisplay *> *displays = waiting.allObjects;
    [waiting removeAllObjects];
    for (LoomMacDisplay *display in displays) if (display.sceneChanged) display.sceneChanged();
}

static id<MTLDepthStencilState> depthState(NSUInteger compare) {
    static id<MTLDepthStencilState> states[8];
    if (compare != MTLCompareFunctionLess && compare != MTLCompareFunctionLessEqual && compare != MTLCompareFunctionAlways) return nil;
    if (!states[compare]) {
        MTLDepthStencilDescriptor *plan = [MTLDepthStencilDescriptor new];
        plan.depthCompareFunction = (MTLCompareFunction)compare;
        plan.depthWriteEnabled = compare == MTLCompareFunctionLess;
        states[compare] = [gpu newDepthStencilStateWithDescriptor:plan];
    }
    return states[compare];
}

static id<MTLSamplerState> samplerOf(NSUInteger key) {
    static NSMutableDictionary<NSNumber *, id<MTLSamplerState>> *known;
    static const MTLSamplerAddressMode wraps[] = {
        MTLSamplerAddressModeRepeat, MTLSamplerAddressModeClampToEdge, MTLSamplerAddressModeMirrorRepeat, MTLSamplerAddressModeClampToZero
    };
    if (!known) known = [NSMutableDictionary new];
    id<MTLSamplerState> sampler = known[@(key)];
    if (sampler || (key >> 5 & 3) > 2) return sampler;
    MTLSamplerDescriptor *plan = [MTLSamplerDescriptor new];
    plan.sAddressMode = wraps[key & 3];
    plan.tAddressMode = wraps[key >> 2 & 3];
    plan.minFilter = plan.magFilter = key & 16 ? MTLSamplerMinMagFilterLinear : MTLSamplerMinMagFilterNearest;
    plan.mipFilter = (MTLSamplerMipFilter)(key >> 5 & 3);
    plan.maxAnisotropy = key & 128 ? 4 : 1;
    if (key & 256) plan.compareFunction = MTLCompareFunctionLess;
    sampler = [gpu newSamplerStateWithDescriptor:plan];
    known[@(key)] = sampler;
    return sampler;
}

static BOOL isSide(size_t side) { return side > 0 && side <= longestSide; }

static BOOL isPassing(id<MTLTexture> target) { return target && !target.framebufferOnly && !(target.usage & MTLTextureUsageShaderRead); }

@implementation LoomSceneLayer {
    id<MTLTexture> _targets[mostSlots];
    id<MTLRenderCommandEncoder> _pass;
    id<CAMetalDrawable> _drawable;
    int _flying;
    BOOL _isAwaited, _isWatched, _hasShown, _hasGivenBack, _isAsking, _isStill;
    CFTimeInterval _keeps, _restsAt, _fullSince;
    NSHashTable<id<CAMetalDrawable>> *_lent;
    __weak id<CAMetalDrawable> _presented;
    NSUInteger _turn;
    NSData *_words;
    id<MTLBuffer> _numbers;
    LoomSceneStore *_store;
    NSMutableDictionary<NSNumber *, LoomSceneProgram *> *_programs;
    id<MTLTexture> _still;
}

+ (CFTimeInterval)coveredDelay { return coveredDelay; }
+ (void)setCoveredDelay:(CFTimeInterval)delay { coveredDelay = delay; }

+ (BOOL)hasPipelines:(uint64_t)wanted text:(const uint8_t *)text length:(size_t)length display:(LoomMacDisplay *)display {
    if (!(wanted & ~built)) return YES;
    if (!builder) {
        waiting = NSHashTable.weakObjectsHashTable;
        builder = dispatch_queue_create("loom.scene.pipelines", dispatch_queue_attr_make_with_qos_class(NULL, QOS_CLASS_USER_INITIATED, 0));
    }
    if (display) [waiting addObject:display];
    uint64_t fresh = wanted & ~asked;
    if (!fresh) return NO;
    asked |= fresh;
    NSString *source = [[NSString alloc] initWithBytes:text length:length encoding:NSUTF8StringEncoding] ?: @"";
    dispatch_async(builder, ^{
        build(fresh, source, ^(id<MTLDevice> device, NSArray *made, NSData *needs) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (!gpu) { gpu = device; queue = [device newCommandQueue]; }
                for (NSUInteger i = 0; i < mostPipelines; i++) {
                    if (made[i] == NSNull.null) continue;
                    pipelines[i] = made[i];
                    rows[i] = ((const PipelineRow *)needs.bytes)[i];
                    built |= 1ull << i;
                }
                wake();
            });
        });
    });
    return NO;
}

+ (BOOL)hasProgram:(uint64_t)identifier text:(const uint8_t *)text length:(size_t)length display:(LoomMacDisplay *)display {
    if (!gpu) return NO;
    if (!programs) programs = [NSMutableDictionary new];
    CFTimeInterval now = CACurrentMediaTime();
    LoomSceneProgram *program = programs[@(identifier)];
    if (!program) {
        if (programs.count >= mostPrograms) {
            NSNumber *oldest = nil;
            for (NSNumber *key in programs) if (!oldest || programs[key]->usedAt < programs[oldest]->usedAt) oldest = key;
            if (now - programs[oldest]->usedAt < 5) return NO;
            [programs removeObjectForKey:oldest];
        }
        LoomSceneProgram *made = program = programs[@(identifier)] = [LoomSceneProgram new];
        NSString *source = [[NSString alloc] initWithBytes:text length:length encoding:NSUTF8StringEncoding] ?: @"";
        dispatch_async(builder, ^{
            buildProgram(made, source);
            dispatch_async(dispatch_get_main_queue(), ^{
                made->isBuilt = YES;
                wake();
            });
        });
    }
    program->usedAt = now;
    if (!program->isBuilt && display) [waiting addObject:display];
    return program->isBuilt && program->pipeline;
}

- (instancetype)init {
    if ((self = [super init])) {
        self.device = gpu;
        self.opaque = NO;
        self.anchorPoint = CGPointZero;
        self.actions = @{@"bounds": NSNull.null, @"position": NSNull.null, @"contents": NSNull.null, @"contentsScale": NSNull.null};
        [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(windowChanged:) name:NSWindowDidChangeOcclusionStateNotification object:nil];
    }
    return self;
}

- (void)windowChanged:(nullable NSNotification *)change {
    CALayer *layer = self;
    while (layer && ![layer.delegate isKindOfClass:NSView.class]) layer = layer.superlayer;
    NSWindow *window = ((NSView *)layer.delegate).window;
    if (window && (!change || window == change.object)) self.isCovered = !(window.occlusionState & NSWindowOcclusionStateVisible);
}

- (void)setIsCovered:(BOOL)isCovered {
    if (_isCovered == isCovered) return;
    _isCovered = isCovered;
    _turn++;
    if (isCovered) [self rest];
    else [self comeBack:20];
}

- (void)comeBack:(int)tries {
    if (!_hasGivenBack || _isCovered || !tries) return;
    @autoreleasepool {
        if (![self isFull] && [self show:_words.bytes count:_words.length / 8 numbers:_numbers store:_store]) return;
    }
    __weak LoomSceneLayer *layer = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 50 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ [layer comeBack:tries - 1]; });
}

- (void)rest {
    NSUInteger turn = ++_turn;
    __weak LoomSceneLayer *layer = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(coveredDelay * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{ [layer giveBack:turn]; });
}

- (void)giveBack:(NSUInteger)turn {
    if (turn != _turn || !_hasShown) return;
    [self clear];
    self.drawableSize = CGSizeMake(1, 1);
    _hasGivenBack = YES;
}

- (void)clear {
    for (int i = 0; i < mostSlots; i++) _targets[i] = nil;
}

+ (NSArray<CALayer *> *)stillsUnder:(NSArray<CALayer *> *)roots {
    NSMutableArray<CALayer *> *open = [roots mutableCopy], *stills = [NSMutableArray new];
    while (open.count) {
        CALayer *layer = open.lastObject;
        [open removeLastObject];
        if (layer.hidden) continue;
        [open addObjectsFromArray:layer.sublayers ?: @[]];
        if (![layer isKindOfClass:LoomSceneLayer.class] || !layer.superlayer) continue;
        CALayer *still;
        @autoreleasepool { still = [(LoomSceneLayer *)layer still]; }
        if (!still) continue;
        [layer.superlayer insertSublayer:still above:layer];
        [stills addObject:still];
    }
    return stills;
}

- (CALayer *)still {
    id<MTLCommandBuffer> frame = _words ? [queue commandBuffer] : nil;
    if (!frame) return nil;
    const uint64_t *words = _words.bytes;
    _isStill = YES;
    BOOL isWhole = [self carryOut:words until:words + _words.length / 8 numbers:_numbers store:_store in:frame] && !_pass;
    [_pass endEncoding];
    id<MTLTexture> picture = _still;
    _pass = nil;
    _still = nil;
    _isStill = NO;
    if (!_isWatched) [self clear];
    if (!isWhole || !picture) return nil;
    size_t width = picture.width, height = picture.height, row = (width * 4 + 255) & ~(size_t)255;
    id<MTLBuffer> pixels = [gpu newBufferWithLength:row * height options:MTLResourceStorageModeShared];
    id<MTLBlitCommandEncoder> copy = pixels ? [frame blitCommandEncoder] : nil;
    if (!copy) return nil;
    [copy copyFromTexture:picture sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(width, height, 1)
                 toBuffer:pixels destinationOffset:0 destinationBytesPerRow:row destinationBytesPerImage:row * height];
    [copy endEncoding];
    [frame commit];
    [frame waitUntilCompleted];
    if (frame.status != MTLCommandBufferStatusCompleted) return nil;
    CGDataProviderRef bytes = CGDataProviderCreateWithCFData((__bridge CFDataRef)[NSData dataWithBytes:pixels.contents length:row * height]);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(width, height, 8, 32, row, space, kCGBitmapByteOrder32Little | (CGBitmapInfo)kCGImageAlphaPremultipliedFirst, bytes, NULL, false, kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(bytes);
    if (!image) return nil;
    CALayer *still = CALayer.layer;
    still.anchorPoint = self.anchorPoint;
    still.bounds = self.bounds;
    still.position = self.position;
    still.transform = self.transform;
    still.zPosition = self.zPosition;
    still.opaque = self.opaque;
    still.opacity = self.opacity;
    still.contentsGravity = self.contentsGravity;
    still.contentsScale = self.contentsScale;
    still.contents = (__bridge id)image;
    CGImageRelease(image);
    return still;
}

- (NSUInteger)targetCount {
    NSUInteger count = 0;
    for (int i = 0; i < mostSlots; i++) count += _targets[i] != nil;
    return count;
}

- (id<CAMetalDrawable>)nextDrawable {
    id<CAMetalDrawable> next = [super nextDrawable];
    if (!_lent) _lent = NSHashTable.weakObjectsHashTable;
    if (next) [_lent addObject:next];
    return next;
}

- (BOOL)isFull {
    NSUInteger used = _hasShown;
    @autoreleasepool {
        id<CAMetalDrawable> presented = _presented;
        for (id<CAMetalDrawable> lent in _lent.allObjects) used += lent != presented;
    }
    BOOL isFull = used >= mostDrawables;
    if (!isFull) _fullSince = 0;
    else if (!_fullSince) _fullSince = CACurrentMediaTime();
    return isFull;
}

- (BOOL)takesFrame {
    _isAwaited = _flying >= 2;
    if (_isAwaited) return NO;
    if (![self isFull]) return YES;
    if (_isAsking) return NO;
    _isAsking = YES;
    CFTimeInterval wait = MIN(MAX(CACurrentMediaTime() - _fullSince, 0.004), 0.25);
    __weak LoomSceneLayer *layer = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(wait * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{ [layer askAgain]; });
    return NO;
}

- (void)askAgain {
    _isAsking = NO;
    if (self.owner.sceneChanged) self.owner.sceneChanged();
}

- (BOOL)draw:(const uint64_t *)words count:(size_t)count bytes:(const uint8_t *)bytes length:(size_t)length store:(LoomSceneStore *)store {
    @autoreleasepool {
        id<MTLBuffer> numbers = length ? [gpu newBufferWithBytes:bytes length:length options:MTLResourceStorageModeShared] : nil;
        NSMutableDictionary<NSNumber *, LoomSceneProgram *> *held = _programs;
        _programs = nil;
        if (![self show:words count:count numbers:numbers store:store]) {
            _programs = held;
            return NO;
        }
        _words = [NSData dataWithBytes:words length:count * sizeof *words];
        _numbers = numbers;
        _store = store;
        return YES;
    }
}

- (BOOL)show:(const uint64_t *)words count:(size_t)count numbers:(id<MTLBuffer>)numbers store:(LoomSceneStore *)store {
    id<MTLCommandBuffer> frame = [queue commandBuffer];
    BOOL isWhole = frame && numbers && [self carryOut:words until:words + count numbers:numbers store:store in:frame] && !_pass;
    [_pass endEncoding];
    id<CAMetalDrawable> drawable = _drawable;
    _pass = nil;
    _drawable = nil;
    if (!isWhole || !drawable) return NO;
    _flying++;
    __weak LoomSceneLayer *layer = self;
    [frame addCompletedHandler:^(id<MTLCommandBuffer> done) {
        dispatch_async(dispatch_get_main_queue(), ^{ [layer land]; });
    }];
    self.presentsWithTransaction = !_hasShown;
    if (_hasShown) [frame presentDrawable:drawable];
    [frame commit];
    if (!_hasShown) {
        [frame waitUntilScheduled];
        [drawable present];
    }
    _presented = drawable;
    _hasShown = YES;
    _restsAt = CACurrentMediaTime() + _keeps;
    if (!_isWatched) [self watch];
    _hasGivenBack = NO;
    if (_isCovered) [self rest];
    return YES;
}

- (void)land {
    _flying--;
    [self windowChanged:nil];
    if (!_isAwaited) return;
    _isAwaited = NO;
    if (self.owner.sceneChanged) self.owner.sceneChanged();
}

- (void)watch {
    CFTimeInterval left = _restsAt - CACurrentMediaTime();
    _isWatched = left > 0.01;
    if (!_isWatched) {
        [self clear];
        return;
    }
    __weak LoomSceneLayer *layer = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(left * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{ [layer watch]; });
}

- (BOOL)place:(NSUInteger)slot format:(uint64_t)format width:(size_t)width height:(size_t)height samples:(NSUInteger)samples isPassing:(BOOL)isPassing {
    if (slot == screenSlot || slot >= mostSlots || !isSide(width) || !isSide(height) || (samples != 1 && samples != 4)) return NO;
    if (format != MTLPixelFormatR8Unorm && format != MTLPixelFormatRGBA8Unorm && format != MTLPixelFormatBGRA8Unorm
        && format != MTLPixelFormatBGRA8Unorm_sRGB && format != MTLPixelFormatDepth32Float) return NO;
    MTLTextureUsage usage = isPassing ? MTLTextureUsageRenderTarget : MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
    id<MTLTexture> old = _targets[slot];
    if (old && old.width == width && old.height == height && old.pixelFormat == format && old.sampleCount == samples && old.usage == usage) return YES;
    MTLTextureDescriptor *plan = [MTLTextureDescriptor new];
    plan.textureType = samples > 1 ? MTLTextureType2DMultisample : MTLTextureType2D;
    plan.pixelFormat = (MTLPixelFormat)format;
    plan.width = width;
    plan.height = height;
    plan.sampleCount = samples;
    plan.usage = usage;
    plan.storageMode = MTLStorageModePrivate;
    if (@available(macOS 11.0, *)) {
        if (isPassing && [gpu supportsFamily:MTLGPUFamilyApple1]) plan.storageMode = MTLStorageModeMemoryless;
    }
    _targets[slot] = [gpu newTextureWithDescriptor:plan];
    return _targets[slot] != nil;
}

- (id<MTLTexture>)target:(NSUInteger)slot {
    if (slot != screenSlot) return slot < mostSlots ? _targets[slot] : nil;
    if (_isStill) return _still;
    if (!_drawable) _drawable = [self nextDrawable];
    return _drawable.texture;
}

- (BOOL)carryOut:(const uint64_t *)word until:(const uint64_t *)end numbers:(id<MTLBuffer>)numbers store:(LoomSceneStore *)store in:(id<MTLCommandBuffer>)frame {
    static const uint8_t sizes[] = {0, 1, 2, 5, 1, 1, 1, 2, 2, 2, 2, 1, 1, 2, 2, 2};
    id<MTLTexture> shown[4] = {nil};
    const PipelineRow *row = NULL;
    LoomSceneMesh *mesh = nil;
    BOOL isSet = NO;
    Records bound[2][mostPlaces] = {0};
    uint32_t pictures[2] = {0};
    for (NSUInteger kind = 0; word < end; word += sizes[kind]) {
        kind = *word & 0xff;
        if (!kind || kind >= sizeof sizes || end - word < sizes[kind] || (kind > 3) != (_pass != nil)) return NO;
        uint64_t head = *word, more = sizes[kind] > 1 ? word[1] : 0;
        NSUInteger a = head >> 8 & 0xff, b = head >> 16 & 0xff, c = head >> 24 & 0xff, high = head >> 32;
        NSUInteger x = high & 0xffff, y = high >> 16;
        if (kind >= 10 && kind <= 12 && a >= mostPlaces) return NO;
        switch (kind) {
            case 1: {
                if (!isSide(x) || !isSide(y)) return NO;
                MTLPixelFormat format = a ? MTLPixelFormatBGRA8Unorm_sRGB : MTLPixelFormatBGRA8Unorm;
                if (_isStill) {
                    MTLTextureDescriptor *plan = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:x height:y mipmapped:NO];
                    plan.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
                    plan.storageMode = MTLStorageModePrivate;
                    _still = [gpu newTextureWithDescriptor:plan];
                    break;
                }
                if (self.pixelFormat != format || !_hasShown) {
                    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
                    self.pixelFormat = format;
                    self.colorspace = space;
                    CGColorSpaceRelease(space);
                }
                if (self.framebufferOnly != !b) self.framebufferOnly = !b;
                if (!CGSizeEqualToSize(self.drawableSize, CGSizeMake(x, y))) self.drawableSize = CGSizeMake(x, y);
                _keeps = c * 0.1;
                break;
            }
            case 2:
                if (![self place:a format:more width:x height:y samples:b isPassing:c != 0]) return NO;
                break;
            case 3: {
                NSUInteger slots[4] = {a, b, high & 0xff, c};
                NSUInteger load = high >> 8 & 0xff;
                BOOL keepsDepth = high >> 16 & 1;
                MTLRenderPassDescriptor *plan = [MTLRenderPassDescriptor renderPassDescriptor];
                id<MTLTexture> like = nil;
                for (int i = 0; i < 4; i++) {
                    shown[i] = nil;
                    if (slots[i] == noSlot) continue;
                    id<MTLTexture> target = [self target:slots[i]];
                    if (!target || (target.pixelFormat == MTLPixelFormatDepth32Float) != (i == 2)) return NO;
                    if (!like) like = target;
                    if (target.width != like.width || target.height != like.height) return NO;
                    if (target.sampleCount != (i < 3 ? like.sampleCount : 1)) return NO;
                    for (int j = 0; j < i; j++) if (target == shown[j]) return NO;
                    shown[i] = target;
                }
                if (!like || load > MTLLoadActionClear) return NO;
                if (shown[3] && (like.sampleCount == 1 || shown[3].pixelFormat != shown[0].pixelFormat)) return NO;
                if (load == MTLLoadActionLoad && (isPassing(shown[0]) || isPassing(shown[1]))) return NO;
                if (keepsDepth && isPassing(shown[2])) return NO;
                for (int i = 0; i < 2; i++) {
                    float color[4];
                    memcpy(color, word + 1 + i * 2, sizeof color);
                    if (!shown[i]) continue;
                    plan.colorAttachments[i].texture = shown[i];
                    plan.colorAttachments[i].loadAction = (MTLLoadAction)load;
                    plan.colorAttachments[i].clearColor = MTLClearColorMake(color[0], color[1], color[2], color[3]);
                    plan.colorAttachments[i].storeAction = isPassing(shown[i]) ? MTLStoreActionDontCare : MTLStoreActionStore;
                }
                if (shown[3]) {
                    plan.colorAttachments[0].resolveTexture = shown[3];
                    plan.colorAttachments[0].storeAction = MTLStoreActionMultisampleResolve;
                }
                if (shown[2]) {
                    plan.depthAttachment.texture = shown[2];
                    plan.depthAttachment.loadAction = MTLLoadActionClear;
                    plan.depthAttachment.clearDepth = 1;
                    plan.depthAttachment.storeAction = keepsDepth ? MTLStoreActionStore : MTLStoreActionDontCare;
                }
                _pass = [frame renderCommandEncoderWithDescriptor:plan];
                [_pass setFrontFacingWinding:MTLWindingCounterClockwise];
                row = NULL;
                mesh = nil;
                isSet = NO;
                memset(bound, 0, sizeof bound);
                memset(pictures, 0, sizeof pictures);
                break;
            }
            case 4:
                [_pass endEncoding];
                _pass = nil;
                break;
            case 5: case 15: {
                LoomSceneProgram *program = kind == 15 ? _programs[@(more)] ?: programs[@(more)] : nil;
                if (kind == 15 ? !program || !program->isBuilt || !program->pipeline || program->place != a : a >= mostPipelines || !(built >> a & 1)) return NO;
                if (program) {
                    if (!_programs) _programs = [NSMutableDictionary new];
                    _programs[@(more)] = program;
                }
                row = program ? &program->row : &rows[a];
                for (int i = 0; i < 3; i++) {
                    if (shown[i].pixelFormat != row->formats[i] || (shown[i] && shown[i].sampleCount != row->samples)) return NO;
                }
                [_pass setRenderPipelineState:program ? program->pipeline : pipelines[a]];
                break;
            }
            case 6:
                if (!depthState(a) || b > MTLCullModeBack) return NO;
                [_pass setDepthStencilState:depthState(a)];
                [_pass setCullMode:(MTLCullMode)b];
                [_pass setDepthBias:c ? 2 : 0 slopeScale:c ? 2.5 : 0 clamp:c ? 0.02 : 0];
                isSet = YES;
                break;
            case 7: {
                size_t width = more >> 32 & 0xffff, height = more >> 48;
                id<MTLTexture> like = shown[0] ?: shown[1] ?: shown[2];
                if (!width || !height || x + width > like.width || y + height > like.height) return NO;
                [_pass setScissorRect:(MTLScissorRect){x, y, width, height}];
                break;
            }
            case 8: {
                NSUInteger index = a & 15, stage = a >> 4 & 1, stride = head >> 16 & 0xffff;
                if (index >= mostPlaces || !stride || !more || high > numbers.length || (high & 15) || more > (numbers.length - high) / stride) return NO;
                bound[stage][index] = (Records){stride, more};
                if (stage) {
                    [_pass setFragmentBuffer:numbers offset:high atIndex:index];
                } else {
                    [_pass setVertexBuffer:numbers offset:high atIndex:index];
                    if (!index) mesh = nil;
                }
                break;
            }
            case 9:
                mesh = [store meshOf:more];
                if (!mesh) return NO;
                [_pass setVertexBuffer:mesh->buffer offset:0 atIndex:0];
                bound[0][0] = (Records){mesh->corner, 0};
                break;
            case 10: case 11: {
                id<MTLTexture> picture = kind == 10 ? [store pictureOf:more decoded:b != 0] : b < mostSlots ? (b ? _targets[b] : _isStill ? _still : _drawable.texture) : nil;
                if (!picture || picture.sampleCount > 1 || !(picture.usage & MTLTextureUsageShaderRead)) return NO;
                for (int i = 0; i < 4; i++) if (picture == shown[i]) return NO;
                [_pass setFragmentTexture:picture atIndex:a];
                pictures[0] |= 1u << a;
                break;
            }
            case 12: {
                id<MTLSamplerState> sampler = samplerOf(head >> 16 & 0x1ff);
                if (!sampler) return NO;
                [_pass setFragmentSamplerState:sampler atIndex:a];
                pictures[1] |= 1u << a;
                break;
            }
            default: {
                BOOL isStrip = kind == 13 && a;
                if (!row || !isSet || !high || !more || more > 1 << 24) return NO;
                if ((row->stepped == strip) != isStrip || (isStrip ? high != 4 : high % 3)) return NO;
                for (int i = 0; i < 9; i++) if (row->records[i] && row->records[i] != bound[i > 3][i > 3 ? i - 4 : i].size) return NO;
                for (int i = 0; i < 2; i++) if (row->pictures[i] & ~pictures[i]) return NO;
                if (row->stepped < 4 && more > bound[0][row->stepped].count) return NO;
                if (kind == 13) {
                    if (!isStrip && row->records[0] && row->stepped) return NO;
                    [_pass drawPrimitives:isStrip ? MTLPrimitiveTypeTriangleStrip : MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:high instanceCount:more];
                } else {
                    if (!mesh || high > mesh->count) return NO;
                    [_pass drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:high indexType:MTLIndexTypeUInt32
                                     indexBuffer:mesh->buffer indexBufferOffset:mesh->start instanceCount:more];
                }
            }
        }
    }
    return YES;
}

@end
