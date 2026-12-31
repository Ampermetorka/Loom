import LoomApp

public final class SearchInteractions {
    public let stateModified: (SearchState, Bool) -> Void
    public let textModified: (SearchState) -> Void
    public let responderModified: (SearchState) -> Void

    public init(_ state: @escaping (SearchState, Bool) -> Void, _ text: @escaping (SearchState) -> Void, responderModified: @escaping (SearchState) -> Void = { _ in }) {
        stateModified = state
        textModified = text
        self.responderModified = responderModified
    }
}
