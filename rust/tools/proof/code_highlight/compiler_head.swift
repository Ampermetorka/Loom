import Foundation

public struct LoomSourceFix {}
public struct LoomCompilationFailure {
    init(message: String, line: Int, column: Int, file: String?, fix: LoomSourceFix?) {}
}
