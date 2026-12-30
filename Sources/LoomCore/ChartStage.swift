import Foundation

public enum ChartStage {
    case error, skeleton, plot
}

extension ChartOptions {
    public var stage: ChartStage { !error.isEmpty ? .error : loading ? .skeleton : .plot }
}
