import Foundation

public enum GlassProgramEntry: UInt32, CaseIterable, Sendable {
    case glassFrag = 1, tintFrag, rimFrag
    case vibrantFrag, groupFrag, overFrag, clipFrag, displaceFrag, foregroundFrag
    case capture, copyBase, copyBlur, downsample
    case pathCS, blurCS, gradientsCS, roundedCS, clearCS, unionCS, borderCS
    case keepFrag, mixFrag
    case floodInitCS, floodJumpCS, floodFieldCS
    case softenCS, normalsCS
}

public enum GlassProgramTarget: Equatable, Sendable {
    case frame
    case texture(Int, mip: Int)
    case image
}
