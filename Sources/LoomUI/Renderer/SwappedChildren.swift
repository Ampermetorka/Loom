import CLoomHost
import Foundation
import LoomCore

final class SwappedChildren {
    private(set) var old: (picture: FlightPicture, swap: LoomChildSwap)?
    var videos: [ObjectIdentifier: FlightPicture] = [:]
    var range: (start: UInt64, end: UInt64, area: Area)?
}
