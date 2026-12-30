import Foundation

struct LoomTextFindScope: Equatable {
    let rowCount: Int, width: CGFloat, revision: UInt64, identity: UInt64
    init(_ count: Int, _ width: CGFloat, _ revision: UInt64, _ identity: UInt64) { (rowCount, self.width, self.revision, self.identity) = (count, width, revision, identity) }
}
