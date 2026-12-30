import LoomSIMD

struct AsciiInput3D {
    var width: Int
    var height: Int
    var cols: Int
    var rows: Int
    var config: Ascii3DConfig
    var cellWidth: Int = 6
    var cellHeight: Int = 10
    var time: Float = 0
    var background: UInt32 = 0
    var fogColor: UInt32 = 0
    var sets: [F4] = [F4(1, 0, 0, 1)]
    var tints: [F4] = [.zero]
    var fineLevel: Int = 1
    var fineRects: [F4] = []
}
