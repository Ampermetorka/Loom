import CLoomHost
import Foundation
@testable import LoomRenderer

struct Tile {
    let rect: CGRect
    let ink: Ink
    let radius: Double
    let border: Double
    let gradient: Gradient?
    let shadow: Bool
}

var tiles: [Tile] = []
for i in 0..<512 {
    let rect = CGRect(x: Double(i % 32)*3 + 0.25, y: Double(i / 32)*4 + 0.5, width: 5.5, height: 6.25)
    let ink = Ink(rgba: (UInt32(i) &* 2654435761) | 255)
    let gradient = i % 8 == 0 ? Gradient(stops: [(0, ink), (1, Ink(rgba: 0x3399aaff))], angle: 35) : nil
    tiles.append(Tile(rect: rect, ink: ink, radius: Double(i%3)*0.75, border: i%4 == 0 ? 0.5 : 0, gradient: gradient, shadow: i%32 == 0))
}
let edge = Ink(rgba: 0x22aaff99)
let shade = Ink(rgba: 0x11111177)
let arguments = CommandLine.arguments
var timings: [UInt64] = []
let captured = loom_host_capture(arguments[2], 96, 72, Float(arguments[3])!, { _, _, scale, _ in
    var canvas = Canvas()
    canvas.scale = Double(scale)
    let start = DispatchTime.now().uptimeNanoseconds
    for tile in tiles {
        if tile.shadow { canvas.shadow(tile.rect, radius: tile.radius, dx: 0, dy: 1, blur: 2, shade) }
        canvas.fill(tile.rect, Radii(tile.radius), tile.ink, gradient: tile.gradient, border: tile.border, borderInk: edge)
    }
    timings.append(DispatchTime.now().uptimeNanoseconds - start)
}, { _,_,_,_,_,_ in }, { _,_,_,_,_,_ in }, { _,_,_ in }, { index in index < 30 })
precondition(captured)
print(timings.map(String.init).joined(separator: " "))
