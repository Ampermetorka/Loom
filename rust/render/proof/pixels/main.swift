import CLoomHost
import Foundation
@testable import LoomRenderer

let arguments = CommandLine.arguments
let bench = arguments[1] == "--bench"
let rows = bench ? [] : try String(contentsOfFile: arguments[1], encoding: .utf8).split(separator: "\n").map { $0.split(separator: " ") }

var textBlocks: [Int: UInt32] = [:]
var pictures: [Int: UInt32] = [:]

func draw(_ range: Range<Int>, _ canvas: Canvas) {
    var index = range.lowerBound
    while index < range.upperBound {
        let row = rows[index]
        index += 1
        func n(_ column: Int) -> Double { Double(row[column])! }
        func color(_ column: Int) -> Ink { Ink(rgba: UInt32(row[column], radix: 16)!) }
        func rect() -> CGRect { CGRect(x: n(1), y: n(2), width: n(3), height: n(4)) }
        func group(_ count: Int) -> Range<Int> {
            defer { index += count }
            return index..<(index + count)
        }
        switch row[0] {
        case "quad", "glass", "gradient":
            let gradient: Gradient? = row[0] == "gradient" ? Gradient(stops: stride(from: 10, to: row.count, by: 2).map { (n($0), color($0+1)) }, angle: n(9)) : nil
            canvas.fill(rect(), Radii(n(5)), color(6), gradient: gradient, border: n(7), borderInk: color(8))
        case "text":
            let key = index - 1
            if textBlocks[key] == nil {
                let face = String(row[4]), first = String(row[5]), second = String(row[7])
                loom_text_begin()
                loom_text_span(first,face,Float(n(3)),400,0,color(6).packed,0,0)
                loom_text_span(second,face,Float(n(3)),700,0,color(8).packed,0,0)
                loom_text_base(face,Float(n(3)),400,0,color(6).packed)
                loom_text_line(0,UInt32(first.utf8.count + second.utf8.count),false,0,0)
                textBlocks[key] = loom_text_end()
            }
            loom_text_paint(textBlocks[key]!,0,Float(n(1)),Float(n(2)),1,Float(canvas.alpha),false,0)
        case "picture":
            let key = index - 1
            if pictures[key] == nil {
                let rgba = (6..<10).flatMap { column -> [UInt8] in
                    let v = UInt32(row[column], radix: 16)!
                    return [24,16,8,0].map { UInt8(truncatingIfNeeded: v >> $0) }
                }
                let handle = loom_image_create()
                precondition(loom_image_show(handle,2,2,rgba,rgba.count))
                pictures[key] = handle
            }
            let tint = row.count > 10 ? color(10) : nil
            precondition(canvas.image(pictures[key]!, rect(), picture: rect(), Radii(n(5)), time: 0, tint: tint))
        case "radial", "conic":
            var gradient = Gradient(stops: stride(from: 11, to: row.count, by: 2).map { (n($0), color($0+1)) }, angle: n(10))
            if row[0] == "radial" {
                let frame = rect()
                gradient.radial = (CGPoint(x: frame.minX + n(6)*frame.width, y: frame.minY + n(7)*frame.height), CGSize(width:n(8)*frame.width,height:n(9)*frame.height))
            } else { gradient.conic = CGPoint(x:n(6),y:n(7)) }
            canvas.fill(rect(), Radii(n(5)), nil, gradient: gradient)
        case "pathFill", "pathStroke":
            let fill = row[0] == "pathFill"
            var cursor = fill ? 4 : 8
            func point() -> (Double,Double) {
                defer { cursor += 2 }
                return canvas.t.apply(n(cursor), n(cursor+1))
            }
            var anchor = (0.0,0.0), last = anchor
            loom_path_begin()
            for verb in row[1] {
                switch verb {
                case "0":
                    last = point()
                    anchor = last
                    loom_path_move(Float(last.0), Float(last.1))
                case "1":
                    last = point()
                    loom_path_line(Float(last.0), Float(last.1))
                case "2":
                    let ctrl = point(), end = point()
                    let a = (last.0 + (ctrl.0-last.0)*2/3, last.1 + (ctrl.1-last.1)*2/3)
                    let b = (end.0 + (ctrl.0-end.0)*2/3, end.1 + (ctrl.1-end.1)*2/3)
                    loom_path_cubic(Float(a.0), Float(a.1), Float(b.0), Float(b.1), Float(end.0), Float(end.1))
                    last = end
                case "3":
                    let a = point(), b = point()
                    last = point()
                    loom_path_cubic(Float(a.0), Float(a.1), Float(b.0), Float(b.1), Float(last.0), Float(last.1))
                case "4":
                    loom_path_close()
                    last = anchor
                default: fatalError("unknown path verb")
                }
            }
            precondition(cursor == row.count)
            if fill { loom_path_fill(color(2).faded(canvas.alpha).packed, n(3) != 0) }
            else {
                for dash in row[7].split(separator: ",") { loom_path_dash(Float(Double(dash)! * canvas.t.magnitude)) }
                loom_path_miter(Float(n(6)))
                loom_path_stroke(color(2).faded(canvas.alpha).packed,Float(n(3) * canvas.t.magnitude),UInt32(n(4)),UInt32(n(5)))
            }
        case "mask":
            let inner = group(Int(row[6])!)
            let cut = inner.lowerBound + Int(n(5))
            precondition(canvas.grouped(canvas.t.area(rect()), clears: false) {
                draw(inner.lowerBound..<cut, canvas)
                loom_group_next()
                var stencil = canvas.opaque(1)
                stencil.clips = []
                draw(cut..<inner.upperBound, stencil)
                return canvas.finish(.mask)
            })
        case "cross":
            let inner = group(Int(row[3])!)
            let cut = inner.lowerBound + Int(n(2))
            precondition(loom_fade_begin())
            draw(inner.lowerBound..<cut, canvas)
            precondition(loom_fade_begin())
            draw(cut..<inner.upperBound, canvas)
            precondition(loom_cross_end(Float(n(1))))
        case "blend":
            let inner = group(Int(row[3])!)
            precondition(loom_fade_begin())
            draw(inner, canvas.opaque(1))
            precondition(loom_mix_end(UInt32(n(1)),n(2) != 0,Float(canvas.alpha)))
        case "edge":
            let left = (8.5 + n(2) / 2048) / canvas.scale
            let right = (20.5 + n(2) / 2048) / canvas.scale
            loom_quad(Float(left), Float(n(1)*2), Float(right-left),2,0,0,0,0,0xffffffff,0,0)
        case "shadow":
            canvas.shadow(rect(), radius: n(5), dx: n(6), dy: n(7), blur: n(8), color(9))
        case "clip":
            let inner = group(Int(row[5])!)
            canvas.clipped(to: Area(rect())) { draw(inner, $0) }
        case "rounded":
            let inner = group(Int(row[6])!)
            canvas.clipping(rect(), Radii(n(5))) { draw(inner, $0) }
        case "opacity":
            let inner = group(Int(row[2])!)
            let faded = canvas.moved(0, 0, opacity: n(1))
            if !faded.faded({ draw(inner, $0); return true }) { draw(inner, faded) }
        case "blur":
            let inner = group(Int(row[2])!)
            loom_blur_begin()
            draw(inner, canvas)
            _ = loom_blur_end(Float(n(1)))
        case "shade":
            let inner = group(Int(row[5])!)
            canvas.shaded(dx:n(1),dy:n(2),radius:n(3),color(4)) { draw(inner,canvas) }
        case "transform":
            let inner = group(Int(row[7])!)
            precondition(loom_turn_begin())
            draw(inner, canvas)
            if !loom_turn_end(Float(n(1)),Float(n(2)),Float(n(3)),Float(n(4)),Float(n(5)),Float(n(6)),Float(canvas.alpha)) {
                var transformed = canvas
                transformed.t = Affine(a:n(1),b:n(2),c:n(3),d:n(4),tx:n(5),ty:n(6)).then(canvas.t)
                draw(inner,transformed)
            }
        default: fatalError("unknown drawing command")
        }
    }
}

var boxes: [(CGRect, Ink)] = []
if bench {
    for i in 0..<4096 {
        let x = Double(i % 92) + 0.25
        let y = Double((i / 92) % 68) + 0.5
        let packed = (UInt32(i) &* 2654435761) | 255
        boxes.append((CGRect(x: x, y: y, width: 3.5, height: 2.25), Ink(rgba: packed)))
    }
}
var timings: [UInt64] = []
let captured = loom_host_capture(arguments[2], 96, 72, Float(arguments[3])!, { _, _, scale, _ in
    var canvas = Canvas()
    canvas.scale = Double(scale)
    if bench {
        let start = DispatchTime.now().uptimeNanoseconds
        for (rect, ink) in boxes { canvas.fill(rect, ink) }
        timings.append(DispatchTime.now().uptimeNanoseconds - start)
    } else { draw(rows.indices, canvas) }
}, { _,_,_,_,_,_ in }, { _,_,_,_,_,_ in }, { _,_,_ in }, { index in bench && index < 30 })
precondition(captured)
for handle in textBlocks.values { loom_text_free(handle) }
for handle in pictures.values { loom_image_close(handle) }
if bench { print(timings.map(String.init).joined(separator: " ")) }
