import CLoomHost
import Foundation
import LoomCore
@_spi(LoomDesktop) import LoomUI

extension PictureSheet {
    static func bgra(_ texels: [SIMD4<UInt8>]) -> [UInt8] {
        var bytes = [UInt8](repeating: 0, count: texels.count * 4)
        var at = 0
        for texel in texels {
            bytes[at] = texel.z
            bytes[at &+ 1] = texel.y
            bytes[at &+ 2] = texel.x
            bytes[at &+ 3] = texel.w
            at &+= 4
        }
        return bytes
    }
}
