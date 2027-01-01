#if LOOM_PORTABLE
import Foundation
import LoomCore

public enum LoomCaches {
    public static func purge() {
        LoomImagePipeline.purge()
        LoomScopedImageCache.removeUnusedFromAll()
        LoomUserPrelude.purgeRetained()
    }
    public static func relieveAllocatorSoon(after delay: Double = 2) {}
}
#endif
