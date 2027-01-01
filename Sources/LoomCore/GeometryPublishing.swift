import Foundation

extension LoomRustSession {
    public func publishViewSize(_ size: CGSize) {
        if let slot = document.meta["widthState"]?.asString { set(slot, .int(Int(size.width))) }
        if let slot = document.meta["heightState"]?.asString { set(slot, .int(Int(size.height))) }
    }
}
