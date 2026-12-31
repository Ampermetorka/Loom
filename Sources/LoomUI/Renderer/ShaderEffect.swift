import LoomCore

extension LoomShaderPass {
    var blurFlags: UInt32 { (extendsEdges ? 1 : 0) | (linearLight ? 2 : 0) | (within == nil ? 0 : 4) }
}
