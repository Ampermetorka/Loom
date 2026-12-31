import Foundation

enum TestPNG {
    struct Picture {
        let width: Int
        let height: Int
        let rgba: [UInt8]

        func rgb(_ x: Int, _ y: Int) -> (r: Int, g: Int, b: Int) {
            let i = (y * width + x) * 4
            return (Int(rgba[i]), Int(rgba[i + 1]), Int(rgba[i + 2]))
        }
    }

    static func decode(_ data: Data) -> Picture? {
        let bytes = [UInt8](data)
        guard bytes.count >= 33, Array(bytes[0..<8]) == [137, 80, 78, 71, 13, 10, 26, 10] else { return nil }
        func u32(_ i: Int) -> Int {
            (Int(bytes[i]) << 24) | (Int(bytes[i + 1]) << 16) | (Int(bytes[i + 2]) << 8) | Int(bytes[i + 3])
        }
        var width = 0, height = 0, colorType = 0
        var idat: [UInt8] = []
        var offset = 8
        while offset + 12 <= bytes.count {
            let length = u32(offset)
            let end = offset + 8 + length
            guard length >= 0, end + 4 <= bytes.count else { return nil }
            let tag = String(decoding: bytes[offset + 4..<offset + 8], as: UTF8.self)
            if tag == "IHDR", length >= 13 {
                width = u32(offset + 8)
                height = u32(offset + 12)
                colorType = Int(bytes[offset + 17])
            } else if tag == "IDAT" {
                idat.append(contentsOf: bytes[offset + 8..<end])
            } else if tag == "IEND" {
                break
            }
            offset = end + 4
        }
        guard width > 0, height > 0, colorType == 2 || colorType == 6, idat.count > 6 else { return nil }
        let bpp = colorType == 6 ? 4 : 3
        let stride = width * bpp
        guard let raw = LoomInflater.zlib(idat, expected: height * (stride + 1)) else { return nil }
        var previous = [UInt8](repeating: 0, count: stride)
        var rgba = [UInt8](repeating: 255, count: width * height * 4)
        for y in 0..<height {
            let rowStart = y * (stride + 1)
            let filter = raw[rowStart]
            var row = Array(raw[rowStart + 1..<rowStart + 1 + stride])
            switch filter {
            case 0: break
            case 1:
                for i in bpp..<stride { row[i] = row[i] &+ row[i - bpp] }
            case 2:
                for i in 0..<stride { row[i] = row[i] &+ previous[i] }
            case 3:
                for i in 0..<stride {
                    let left = i >= bpp ? Int(row[i - bpp]) : 0
                    row[i] = row[i] &+ UInt8((left + Int(previous[i])) >> 1)
                }
            case 4:
                for i in 0..<stride {
                    let a = i >= bpp ? Int(row[i - bpp]) : 0
                    let b = Int(previous[i])
                    let c = i >= bpp ? Int(previous[i - bpp]) : 0
                    let p = a + b - c
                    let pa = abs(p - a), pb = abs(p - b), pc = abs(p - c)
                    let predictor = pa <= pb && pa <= pc ? a : (pb <= pc ? b : c)
                    row[i] = row[i] &+ UInt8(predictor)
                }
            default:
                return nil
            }
            previous = row
            for x in 0..<width {
                let s = x * bpp, d = (y * width + x) * 4
                rgba[d] = row[s]
                rgba[d + 1] = row[s + 1]
                rgba[d + 2] = row[s + 2]
                rgba[d + 3] = bpp == 4 ? row[s + 3] : 255
            }
        }
        return Picture(width: width, height: height, rgba: rgba)
    }
}
