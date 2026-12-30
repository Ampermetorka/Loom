import Foundation
import LoomUI

enum LoomProcessLoad {
    #if DEBUG || LOOM_BENCH
    static let unavailableReason: String? = nil
    static func sample(includingHeap: Bool = true) -> [String: UInt64]? {
        var words = [rusage_info_t?](repeating: nil, count: MemoryLayout<rusage_info_v6>.size / MemoryLayout<rusage_info_t?>.stride)
        guard proc_pid_rusage(getpid(), RUSAGE_INFO_V6, &words) == 0 else { return nil }
        func value(_ field: KeyPath<rusage_info_v6, UInt64>) -> UInt64? {
            guard let offset = MemoryLayout<rusage_info_v6>.offset(of: field) else { return nil }
            return UInt64(UInt(bitPattern: words[offset / MemoryLayout<rusage_info_t?>.stride]))
        }
        guard let instructions = value(\.ri_instructions), let cycles = value(\.ri_cycles), let energy = value(\.ri_energy_nj) else { return nil }
        if !includingHeap { return ["instructions": instructions] }
        var heap = malloc_statistics_t()
        malloc_zone_statistics(nil, &heap)
        return ["instructions": instructions, "cycles": cycles, "nanojoules": energy, "heapBlocks": UInt64(heap.blocks_in_use)]
    }
    #else
    static let unavailableReason = "instruction counters are compiled only into Debug builds and LOOM_BENCH=1 builds"
    static func sample(includingHeap: Bool = true) -> [String: UInt64]? { nil }
    #endif

    static func cpuMilliseconds() -> Double { Double(clock()) * 1000 / Double(CLOCKS_PER_SEC) }
    static func commitFrame() { LoomLayerTransaction.flush() }
}
