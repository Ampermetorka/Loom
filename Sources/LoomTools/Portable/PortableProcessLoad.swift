import Foundation
#if canImport(Darwin)
extension LoomProcessLoad {
    static func footprintKB() -> Double {
        var words = [integer_t](repeating: 0, count: MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<integer_t>.stride)
        var count = mach_msg_type_number_t(words.count)
        guard task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), &words, &count) == KERN_SUCCESS,
              let offset = MemoryLayout<task_vm_info_data_t>.offset(of: \.phys_footprint) else { return 0 }
        let i = offset / MemoryLayout<integer_t>.stride
        guard i + 1 < count else { return 0 }
        return Double(UInt64(UInt32(bitPattern: words[i])) | UInt64(UInt32(bitPattern: words[i + 1])) << 32) / 1024
    }
}
#endif

#if LOOM_PORTABLE
#if os(Windows)
import WinSDK
#endif

enum LoomProcessLoad {
    static func commitFrame() {}

    #if os(Windows)
    static func footprintKB() -> Double {
        var counters = PROCESS_MEMORY_COUNTERS()
        guard K32GetProcessMemoryInfo(GetCurrentProcess(), &counters, DWORD(MemoryLayout<PROCESS_MEMORY_COUNTERS>.size)) else { return 0 }
        return Double(counters.PagefileUsage) / 1024
    }

    static func cpuMilliseconds() -> Double {
        var created = FILETIME(), exited = FILETIME(), kernel = FILETIME(), user = FILETIME()
        guard GetProcessTimes(GetCurrentProcess(), &created, &exited, &kernel, &user) else { return 0 }
        return [kernel, user].reduce(0) { $0 + Double(UInt64($1.dwHighDateTime) << 32 | UInt64($1.dwLowDateTime)) / 10_000 }
    }
    #else
    #if !canImport(Darwin)
    static func footprintKB() -> Double {
        return (try? String(contentsOfFile: "/proc/self/status", encoding: .utf8)).map(privateKB) ?? 0
    }
    #endif

    static func cpuMilliseconds() -> Double {
        var time = timespec()
        guard clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &time) == 0 else { return 0 }
        return Double(time.tv_sec) * 1000 + Double(time.tv_nsec) / 1e6
    }
    #endif

    static func privateKB(ofStatus text: String) -> Double {
        text.split(separator: "\n").reduce(0) { sum, line in
            let words = line.split { $0 == " " || $0 == "\t" }
            guard words.count > 1, words[0] == "RssAnon:" || words[0] == "VmSwap:" else { return sum }
            return sum + (Double(words[1]) ?? 0)
        }
    }
}
#endif
