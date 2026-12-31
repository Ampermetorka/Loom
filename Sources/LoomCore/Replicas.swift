public enum LoomReplicas {
    public static func limit(_ trust: LoomTrust) -> Int { trust == .untrusted ? 64 : 1000 }
}
