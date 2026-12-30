import Foundation

public protocol LoomAudioAssetSource: AnyObject {
    var audioAssetScope: String { get }
    var audioAllowed: Bool { get }
    func audioPayloadData(named name: String) -> Data?
    func loadAudioPayload(named name: String, _ completion: @escaping (Data?) -> Void)
}

extension LoomAudioAssetSource {
    public var audioAllowed: Bool { true }
    public func loadAudioPayload(named name: String, _ completion: @escaping (Data?) -> Void) { completion(audioPayloadData(named: name)) }
}
