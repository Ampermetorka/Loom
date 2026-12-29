import Foundation
import LoomModelPayload

func fnv(_ data: Data) -> UInt64 {
    var hash: UInt64 = 0xcbf2_9ce4_8422_2325
    for byte in data { hash = (hash ^ UInt64(byte)) &* 0x0000_0100_0000_01b3 }
    return hash
}

let arguments = CommandLine.arguments
guard arguments.count == 3 || arguments.count == 4, let runs = Int(arguments[2]), runs > 0, let file = FileManager.default.contents(atPath: arguments[1]) else { exit(2) }
let clock = ContinuousClock()
var times: [Double] = []
var size = -1
var check: UInt64 = 0
var note = ""
var last: Data?
for _ in 0..<runs {
    var encoded: Data?
    let elapsed = clock.measure {
        do { encoded = try GLTFImporter.payload(from: file, options: .standard).encoded() } catch { note = "\(error)" }
    }
    times.append(Double(elapsed.components.seconds) + Double(elapsed.components.attoseconds) / 1e18)
    last = encoded
    size = encoded?.count ?? -1
    check = encoded.map(fnv) ?? 0
}
if arguments.count == 4, let last { try last.write(to: URL(fileURLWithPath: arguments[3])) }
times.sort()
print(String(format: "runs %d | median %.4f ms | best %.4f ms | worst %.4f ms | payload %d | check %016llx | note %@", runs, times[runs / 2] * 1000, times[0] * 1000, times[runs - 1] * 1000, size, check, note))
