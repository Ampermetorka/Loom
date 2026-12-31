public enum SearchFieldState {
    case None
    case Focus
}

public struct SearchState: Equatable {
    public let state: SearchFieldState
    public let request: String
    public let responder: Bool

    public init(state: SearchFieldState, request: String?, responder: Bool = false) {
        self.state = state
        self.request = request ?? ""
        self.responder = responder
    }
}
