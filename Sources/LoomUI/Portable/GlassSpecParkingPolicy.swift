enum LoomHostedGlassParkingPolicy {
    static func shouldRecycle(poolCount: Int) -> Bool { poolCount < 16 }
}
