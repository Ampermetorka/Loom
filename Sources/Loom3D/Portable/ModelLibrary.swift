import Foundation

public enum ModelLibrary {
    private static let lock = NSLock()
    private static var registeredPayloads: [String: Data] = [:]

    package static func payload(_ name: String) -> Data? {
        lock.lock(); defer { lock.unlock() }
        return registeredPayloads[name]
    }

    public static func registerPayload(name: String, data: Data) {
        lock.lock(); defer { lock.unlock() }
        registeredPayloads[name] = data
    }

    public static func unregister(name: String) {
        lock.lock(); defer { lock.unlock() }
        registeredPayloads[name] = nil
    }
}
