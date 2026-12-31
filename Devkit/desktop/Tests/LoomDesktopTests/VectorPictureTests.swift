@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class VectorPictureTests: XCTestCase {
    private let shades = """
    <defs><linearGradient id='across'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient>
    <linearGradient id='leaning' x2='1' y2='1'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient>
    <linearGradient id='mirrored' x2='.5' spreadMethod='reflect'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient>
    <linearGradient id='clear'><stop stop-color='red' stop-opacity='0'/><stop offset='1' stop-color='red'/></linearGradient>
    <radialGradient id='round'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient>
    <clipPath id='box'><rect x='10' y='10' width='80' height='80'/></clipPath>
    <clipPath id='circle'><circle cx='50' cy='50' r='40'/></clipPath>
    <clipPath id='half'><rect width='50' height='100'/></clipPath>
    <clipPath id='halfCircle' clip-path='url(#half)'><circle cx='50' cy='50' r='40'/></clipPath>
    <clipPath id='circleHalf' clip-path='url(#circle)'><rect width='50' height='100'/></clipPath></defs>
    """

    private let sides = "<rect width='50' height='100' fill='red'/><rect x='50' width='50' height='100' fill='red'/>"
    private let rows = "<rect width='100' height='50' fill='red'/><rect y='50' width='100' height='50' fill='red'/>"

    private func shot(_ body: String, size: (Int, Int) = (100, 100), _ modifiers: String = "") throws -> Data {
        let svg = "<svg viewBox='0 0 100 100' preserveAspectRatio='none'>\(shades)\(body)</svg>"
        let source = "ZStack { Svg(\"\"\"\(svg)\"\"\").frame(width: \(size.0), height: \(size.1))\(modifiers) }.frame(width: 200, height: 100)"
        return try pictureData(source, CGSize(width: 200, height: 100))
    }

    func testBlurAndShadowsArePainted() throws {
        func painted(_ body: String) throws -> (Int, Int) -> [UInt8] {
            let vector = try LoomSVG.compile("<svg viewBox='0 0 40 40'>\(body)</svg>").vector
            let bgra = try XCTUnwrap(vector.pixels(width: 80, height: 80, current: Ink(0, 0, 0, 1)), body)
            return { x, y in Array(bgra[(y * 80 + x) * 4..<(y * 80 + x) * 4 + 4]) }
        }
        let square = "<rect x='10' y='10' width='20' height='20' fill='red'"
        let blurred = try painted("\(square) filter='blur(2px)'/>")
        XCTAssertEqual(blurred(40, 40), [0, 0, 255, 255])
        XCTAssertEqual(Double(blurred(19, 40)[3]) + Double(blurred(20, 40)[3]), 255, accuracy: 4)
        XCTAssertEqual(Double(blurred(23, 40)[3]), 206, accuracy: 6)
        XCTAssertEqual(blurred(5, 40), [0, 0, 0, 0])
        let dropped = try painted("\(square) filter='drop-shadow(5px 3px 0 blue)'/>")
        XCTAssertEqual(dropped(58, 58), [0, 0, 255, 255])
        XCTAssertEqual(dropped(65, 60), [255, 0, 0, 255])
        XCTAssertEqual(dropped(65, 24), [0, 0, 0, 0])
        XCTAssertEqual(dropped(72, 40), [0, 0, 0, 0])
        let faded = try painted("<clipPath id='c'><rect width='32' height='40'/></clipPath><g opacity='.5' clip-path='url(#c)' filter='drop-shadow(5px 0 0 blue)'>\(square)/></g>")
        XCTAssertEqual(faded(40, 40), [0, 0, 128, 128])
        XCTAssertEqual(faded(62, 40), [128, 0, 0, 128])
        XCTAssertEqual(faded(66, 40), [0, 0, 0, 0])
    }

    func testWhatLiesOutsideOfTheFrameIsBlurredIntoIt() throws {
        let filter = "<filter id='f' filterUnits='userSpaceOnUse' x='-50' y='-50' width='200' height='200'><feGaussianBlur stdDeviation='3'/></filter>"
        let vector = try LoomSVG.compile("<svg viewBox='10 10 20 20'>\(filter)<rect x='-20' y='-20' width='80' height='80' fill='red' filter='url(#f)'/></svg>").vector
        let bgra = try XCTUnwrap(vector.pixels(width: 40, height: 40, current: Ink(0, 0, 0, 1)))
        XCTAssertEqual(bgra.count, 40 * 40 * 4)
        for (x, y) in [(0, 0), (39, 0), (20, 20), (0, 39), (39, 39)] {
            XCTAssertEqual(Array(bgra[(y * 40 + x) * 4..<(y * 40 + x) * 4 + 4]), [0, 0, 255, 255], "\(x) \(y)")
        }
    }

    func testSmallEffectsInALargePicturePayForTheirGroups() throws {
        let shapes = (0..<80).map { "<rect x='\($0 * 24 + 10)' y='10' width='4' height='4' fill='red' filter='blur(2px)'/>" }.joined()
        let vector = try LoomSVG.compile("<svg viewBox='0 0 2000 2000'>\(shapes)</svg>").vector
        let bgra = try XCTUnwrap(vector.pixels(width: 2000, height: 2000, current: Ink(0, 0, 0, 1)))
        let soft = (0..<80).filter { bgra[(12 * 2000 + $0 * 24 + 12) * 4 + 3] < 255 }
        XCTAssertEqual(soft, Array(0..<66))
        XCTAssertTrue((66..<80).allSatisfy { bgra[(12 * 2000 + $0 * 24 + 12) * 4 + 3] == 255 })
    }

    func testAGroupPastTheLimitIsDrawnWithoutItsEffectAndNotLeftOut() throws {
        let shape = "<rect x='100' y='100' width='1800' height='1300' fill='red'"
        func drawn(_ body: String) throws -> [UInt8] {
            try XCTUnwrap(LoomSVG.compile("<svg viewBox='0 0 2000 1500'>\(body)</svg>").vector.pixels(width: 2000, height: 1500, current: Ink(0, 0, 0, 1)))
        }
        let blurred = "\(shape) filter='blur(3px)'/>"
        let first = try drawn(blurred), both = try drawn(blurred + "\(shape.replacingOccurrences(of: "red", with: "blue")) filter='blur(3px)'/>")
        func pixel(_ bgra: [UInt8], _ x: Int, _ y: Int) -> [UInt8] { Array(bgra[(y * 2000 + x) * 4..<(y * 2000 + x) * 4 + 4]) }
        XCTAssertNotEqual(pixel(first, 100, 700)[3], 255)
        XCTAssertEqual(pixel(both, 1000, 700), [255, 0, 0, 255])
        XCTAssertEqual(pixel(both, 100, 700), [255, 0, 0, 255])
        XCTAssertEqual(pixel(both, 99, 700), pixel(first, 99, 700))
    }

    func testTheMarginLeavesRoomForTheEffect() {
        XCTAssertEqual(PictureFrame.margin(1024, around: CGSize(width: 40, height: 40)), 64)
        XCTAssertEqual(PictureFrame.margin(130.2, around: CGSize(width: 192, height: 177)), 131)
        XCTAssertEqual(PictureFrame.margin(0, around: CGSize(width: 40, height: 40)), 0)
        XCTAssertEqual(PictureFrame.margin(9, around: CGSize(width: 2900, height: 2900)), 0)
        for (width, height) in [(1500, 1500), (1700, 1700), (2000, 2000), (4000, 900), (4096, 10), (2048, 2047)] {
            let margin = PictureFrame.margin(1024, around: CGSize(width: width, height: height))
            XCTAssertGreaterThanOrEqual(margin, 0)
            XCTAssertLessThanOrEqual((width + 2 * margin) * (height + 2 * margin), max(VectorEffectBudget.largestGroup, width * height))
            if width * height > VectorEffectBudget.largestGroup { XCTAssertEqual(margin, 0) }
            XCTAssertLessThanOrEqual(max(width, height) + 2 * margin, 4096)
        }
    }

    func testABlurInsideOfABlurReachesTheFrame() throws {
        let wide = "<rect x='-80' y='-80' width='260' height='260' fill='red'"
        XCTAssertEqual(try shot("<g filter='blur(6px)'>\(wide) filter='blur(8px)'/></g>"), try shot("\(wide)/>"))
    }

    func testAPictureKeepsTheAspectRatioOfItsDrawing() throws {
        func filled(_ ratio: String) throws -> [Bool] {
            let vector = try LoomSVG.compile("<svg width='40' height='20' viewBox='0 0 10 10' preserveAspectRatio='\(ratio)'><rect width='10' height='10' fill='red'/></svg>").vector
            let bgra = try XCTUnwrap(vector.pixels(width: 40, height: 20, current: Ink(0, 0, 0, 1)))
            return [5, 20, 35].map { bgra[(10 * 40 + $0) * 4 + 3] == 255 }
        }
        XCTAssertEqual(try filled("xMidYMid"), [false, true, false])
        XCTAssertEqual(try filled("xMinYMid"), [true, false, false])
        XCTAssertEqual(try filled("none"), [true, true, true])
    }

    func testAShadowOfAStretchedShapeIsNotCut() throws {
        let vector = try LoomSVG.compile("<svg viewBox='0 0 100 100'><g transform='scale(4 .25)'><rect x='2' y='40' width='5' height='40' fill='red' filter='drop-shadow(10px 0 0 blue)'/></g></svg>").vector
        let bgra = try XCTUnwrap(vector.pixels(width: 100, height: 100, current: Ink(0, 0, 0, 1)))
        let shades = [18, 38, 49, 66, 70].map { Array(bgra[(15 * 100 + $0) * 4..<(15 * 100 + $0) * 4 + 4]) }
        XCTAssertEqual(shades, [[0, 0, 255, 255], [0, 0, 0, 0], [255, 0, 0, 255], [255, 0, 0, 255], [0, 0, 0, 0]])
    }

    func testExtremeTransformsAroundAnEffectAreDrawn() throws {
        for transform in ["scale(1e30)", "scale(1e-30)", "scale(0)", "matrix(1e30 -1e30 1e30 1e30 1e30 -1e30)"] {
            let nested = String(repeating: "<g transform='\(transform)'>", count: 14)
            let shape = "<rect width='9' height='9' filter='drop-shadow(1e5px -1e5px 1e4px red) blur(9px)'/>"
            let vector = try LoomSVG.compile("<svg viewBox='0 0 20 20'>\(nested)\(shape)\(String(repeating: "</g>", count: 14))</svg>").vector
            XCTAssertEqual(vector.pixels(width: 20, height: 20, current: Ink(0, 0, 0, 1))?.count, 1600, transform)
        }
    }

    func testAViewBlursWhatLiesOutsideOfItsFrame() throws {
        let wide = "<rect x='-60' y='-60' width='220' height='220' fill='red'"
        XCTAssertEqual(try shot("\(wide) filter='blur(8px)'/>"), try shot("\(wide)/>"))
        let near = "<rect x='20' y='20' width='60' height='60' fill='red'"
        XCTAssertNotEqual(try shot("\(near) filter='blur(8px)'/>"), try shot("\(near)/>"))
    }

    func testTheViewBoxOfAPictureCanStartAnywhere() throws {
        let vector = try LoomSVG.compile("<svg viewBox='30 20 10 10'><rect x='30' y='20' width='5' height='5' fill='red'/></svg>").vector
        let bgra = try XCTUnwrap(vector.pixels(width: 20, height: 20, current: Ink(0, 0, 0, 1)))
        XCTAssertEqual(Array(bgra[0..<4]), [0, 0, 255, 255])
        XCTAssertEqual(Array(bgra[(15 * 20 + 15) * 4..<(15 * 20 + 15) * 4 + 4]), [0, 0, 0, 0])
    }

    func testATintedTranslucentGradientKeepsItsAlphaThroughAClip() throws {
        let body = "<rect width='100' height='100' fill='url(#clear)' clip-path='url(#circle)'/>"
        let opaque = body.replacingOccurrences(of: "#clear", with: "#across")
        XCTAssertNotEqual(try shot(body, ".tint(\"red\")"), try shot(opaque, ".tint(\"red\")"))
    }

    func testAClippedGroupKeepsTheOutlineOfItsClip() throws {
        let round = try shot("<g clip-path='url(#circle)'>\(sides)</g>")
        XCTAssertEqual(round, try shot("<g clip-path='url(#circle)'>\(rows)</g>"))
        XCTAssertNotEqual(round, try shot("<g clip-path='url(#box)'>\(sides)</g>"))
    }

    func testAClipCannotFillAHoleInItsSourcePath() throws {
        let hole = "<path d='M0 0 H100 V100 H0 Z M5 5 H95 V95 H5 Z' fill-rule='evenodd' fill='red' clip-path='url(#circle)'/>"
        XCTAssertEqual(try shot(hole), try shot(""))
    }

    func testACompoundCutoutKeepsItsCoverageInAPicture() throws {
        let swatch = "<circle cx='5' cy='5' r='3' fill='url(#round)'/>"
        for (rule, hole) in [("evenodd", "M32 32 H68 V68 H32 Z"), ("nonzero", "M32 32 V68 H68 V32 Z")] {
            let ring = "M10.25 10.25 H89.75 V89.75 H10.25 Z \(hole)"
            let clip = "<defs><clipPath id='ring'><path d='\(ring)' clip-rule='\(rule)'/></clipPath></defs>"
            let cutout = "<rect x='10.25' y='10.25' width='79.5' height='79.5' fill='red' clip-path='url(#ring)'/>"
            let silhouette = "<path d='\(ring)' fill-rule='\(rule)' fill='red'/>"
            let partial = "<rect x='50' y='10.25' width='39.75' height='79.5' fill='red' clip-path='url(#ring)'/>"
            let expected = try shot(silhouette + swatch)
            XCTAssertEqual(try shot(clip + cutout + swatch), expected, rule)
            XCTAssertNotEqual(try shot(clip + partial + swatch), expected, rule)
            XCTAssertNotEqual(try shot(clip + partial + swatch), try shot(swatch), rule)
        }
    }

    func testAClipOnAClipPathCutsAsWell() throws {
        let cut = try shot("<g clip-path='url(#halfCircle)'>\(rows)</g>")
        XCTAssertEqual(cut, try shot("<g clip-path='url(#circleHalf)'>\(rows)</g>"))
        XCTAssertNotEqual(cut, try shot("<g clip-path='url(#circle)'>\(rows)</g>"))
        XCTAssertNotEqual(cut, try shot("<g clip-path='url(#half)'>\(rows)</g>"))
    }

    func testOverlappingShapesFadeTogether() throws {
        let two = "<rect width='60' height='100' fill='red'/><rect x='40' width='60' height='100' fill='red'/>"
        let three = two + "<rect x='20' width='60' height='100' fill='red'/>"
        XCTAssertEqual(try shot("<g opacity='.5'>\(two)</g>"), try shot("<g opacity='.5'>\(three)</g>"))
        XCTAssertNotEqual(try shot("<g opacity='.5'>\(two)</g>"), try shot(two))
    }

    func testAStretchedStrokeMatchesTheStretchedOutline() throws {
        let line = "<path d='M50 0 V100' stroke='red' stroke-width='10'/>", outline = "<path d='M45 0 H55 V100 H45 Z' fill='red'/>"
        XCTAssertEqual(try shot(line, size: (200, 50)), try shot(outline, size: (200, 50)))
    }

    func testAPictureStaysInsideItsTurnedFrame() throws {
        let wide = "<rect x='-50' y='-50' width='200' height='200' fill='url(#round)'/>"
        let exact = "<rect width='100' height='100' fill='url(#same)'/>"
        let same = "<defs><radialGradient id='same' gradientUnits='userSpaceOnUse' cx='50' cy='50' r='100'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></radialGradient></defs>"
        XCTAssertEqual(try shot(same + exact, ".rotation(90)"), try shot(same + wide.replacingOccurrences(of: "#round", with: "#same"), ".rotation(90)"))
    }

    func testADirectDrawingStaysInsideItsFrame() throws {
        let wide = "<rect x='-20' width='140' height='100' fill='red'/>"
        let exact = "<rect width='100' height='100' fill='red'/>"
        XCTAssertEqual(try shot(wide), try shot(exact))
    }

    func testSvgStrokeTrimAndCapOverrideTheSourceStroke() throws {
        let full = "<path d='M10 50 H90' stroke='red' stroke-width='8' fill='none'/>"
        let half = "<path d='M10 50 H50' stroke='red' stroke-width='8' stroke-linecap='round' fill='none'/>"
        XCTAssertNotEqual(try shot(full), try shot(half))
        XCTAssertEqual(try shot(full, ".stroke(start: 0, end: 0.5).lineCap(\"round\")"), try shot(half))
    }

    func testSvgLineJoinOverridesTheSourceStrokeInThePicture() throws {
        let path = "<path d='M10 85 L50 15 L90 85' stroke='red' stroke-width='10' fill='none'/>"
        let bevel = path.replacingOccurrences(of: "fill=", with: "stroke-linejoin='bevel' fill=")
        XCTAssertNotEqual(try shot(path, size: (100, 50)), try shot(bevel, size: (100, 50)))
        XCTAssertEqual(try shot(path, size: (100, 50), ".lineJoin(\"bevel\")"), try shot(bevel, size: (100, 50)))
    }
}
