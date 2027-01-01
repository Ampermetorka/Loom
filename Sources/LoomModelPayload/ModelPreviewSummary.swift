public enum ModelPreviewPayloadError: Error, Equatable {
    case malformed
    case limitExceeded
    case empty
}
