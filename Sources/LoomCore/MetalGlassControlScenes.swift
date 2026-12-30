import Foundation

public enum MetalGlassControlScenes {
    private static func rim(key: Bool) -> MetalGlassRim {
        var rim = MetalGlassRim()
        rim.keySpread = 1.3962634015954636
        rim.fillSpread = 1.3962634015954636
        rim.diffuseAmountScale = 0.15000000596046448
        rim.diffuseSpreadScale = 0.6499999761581421
        rim.opacity = key ? 1 : 0
        rim.keyColor = [1, 1, 1, key ? 1 : 0]
        rim.fillColor = rim.keyColor
        return rim
    }

    private static let lens: MetalGlassScene = {
        let inputs = MetalGlassInputs(numbers: ["BleedAmount": 0, "BleedBlurRadius": 0, "BleedColorMatrixBlack": 0, "BleedColorMatrixSaturation": 1, "BleedColorMatrixWhite": 1, "BleedDarkenBlend": 1, "BleedDistance0": 1, "BleedDistance1": 0, "BleedHeight": 0, "BleedOpacity": 0, "BlurDistance0": -10, "BlurDistance1": 0, "BlurDistance2": 0, "BlurDistance3": 0, "BlurFillBlurRadius": 0, "BlurFillDarkenOpacity": 0, "BlurFillLightenOpacity": 0, "BlurFillNormalOpacity": 0, "BlurOpacity0": 0, "BlurOpacity1": 0, "BlurOpacity2": 0, "BlurOpacity3": 0, "BlurRadius": 0, "FaceColorMatrixBlack": 0, "FaceColorMatrixMaxLuma": 1, "FaceColorMatrixMaxLumaSDR": 1, "FaceColorMatrixSaturation": 1, "FaceColorMatrixWhite": 1, "FaceOpacity": 1, "InnerRefractionAmount": -6.6, "InnerRefractionHeight": 4.4, "KeyFillHighlightAmount": 0.5, "KeyFillHighlightAngle": 1.5707963267948966, "KeyFillHighlightColorBias": -0.3, "KeyFillHighlightEffectOffset": -1, "KeyFillHighlightHeight": 1, "KeyFillHighlightSpread": 1.5707963267948966, "KeyFillHighlightSpreadSDR": 2.0943951023931953, "MaxHeadroom": 9999, "OuterRefractionAmount": 0, "OuterRefractionHeight": 0, "RefractionDistance0": -1, "RefractionDistance1": 0, "RefractionOpacity": 0, "RingShadowBlurRadius": 3, "RingShadowMask": 0, "RingShadowOffset": 8, "RingShadowOpacity": 0.10000000149011612, "RingShadowStrokeWidth": 4, "SDRGradientDistance0": 0, "SDRGradientDistance1": 0, "SDRHoldingToneEnabled": 0, "SDRHoldingToneWhite": 1, "SDRShadowOpacity": 0, "ShadowAmount": 11, "ShadowBlurRadius": 0, "ShadowColorMatrixBlack": 0, "ShadowColorMatrixSaturation": 1, "ShadowColorMatrixWhite": 1, "ShadowDistanceOffset": 0, "ShadowHeight": 0, "ShadowOpacity": 0.0010000000474974513, "ShadowRadius": 8, "ShadowVibrancyContribution": 0], colors: ["BleedColorMatrixFillColor": [0, 0, 0, 0], "FaceColorMatrixFillColor": [1, 1, 1, 0], "ShadowColorMatrixFillColor": [0, 0, 0, 1]], shadowOffset: [0, 7])
        var s = MetalGlassScene(name: "lens", canvas: [60, 44], scale: 2, backdropScale: 1, marginWidth: 1, smoothness: 8, elements: [MetalGlassElement(frame: [0, 0, 60, 44], cornerRadius: 22, continuous: true, gradientOvalization: 0)], inputs: inputs, rim: rim(key: true))
        var f = MetalGlassForeground()
        f.refractionAmount = 0
        f.refractionHeight = 0
        f.refractionOffset = 0
        f.aberrationAmount = 2.3157894611358643
        f.aberrationHeight = 0
        f.aberrationOffset = 24.44444465637207
        f.aberrationAngle = -0.2617993877991494
        f.edgeStart = -8.800000190734863
        f.edgeEnd = 0
        f.edgeOpacityStart = 1
        f.edgeOpacityEnd = 0
        s.foreground = f
        return s
    }()

    public static func lens(frame: CGRect, canvas: [Double], scale: Double) -> MetalGlassScene? {
        var s = lens
        let h = Double(frame.height), r = h / 2
        s.canvas = canvas
        s.scale = scale
        s.elements = [MetalGlassElement(frame: [Double(frame.minX), Double(frame.minY), Double(frame.width), h], cornerRadius: r, continuous: true, gradientOvalization: 0)]
        s.inputs.numbers[.innerRefractionAmount] = -0.15 * h
        s.inputs.numbers[.innerRefractionHeight] = 0.10 * h
        s.inputs.numbers[.shadowAmount] = 0.25 * h
        if var f = s.foreground {
            f.aberrationAmount = -h / 19
            f.aberrationOffset = r / 0.9
            f.edgeStart = -0.4 * r
            if f.aberrationHeight == 0 { f.aberrationHeight = 1e-3 }
            if f.refractionHeight == 0 { f.refractionHeight = 1e-3 }
            s.foreground = f
        }
        return s
    }
}
