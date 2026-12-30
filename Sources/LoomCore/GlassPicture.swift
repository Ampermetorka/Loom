import Foundation

extension MetalGlassPress.State {
    public var pictureNumbers: [Double] {
        let big = bigGlowOpacity > MetalGlassVibrant.visibleGlow ? bigGlowOpacity : 0
        guard glowOpacity > MetalGlassVibrant.visibleGlow else { return [scale, big, big > 0 ? glowLimit : 0, 0, 0, 0, 0, 0] }
        return [scale, big, glowLimit, glowOpacity, glowSize, glowBaseSize, Double(glowCenter.x), Double(glowCenter.y)]
    }
}
