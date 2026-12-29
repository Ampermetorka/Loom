import Foundation
import LoomCore

enum LoomTextFindPath {
    static func path(of element: Element, within root: Element) -> [Int]? {
        if element === root { return [] }
        guard let parent = element.parent, let index = parent.children.firstIndex(where: { $0 === element }), let path = path(of: parent, within: root) else { return nil }
        return path + [index]
    }

    static func element(at path: [Int], within root: Element, build: ((Element, Int) -> Void)? = nil) -> Element? {
        var current = root
        for index in path {
            if current.isLazy {
                if current.lazyRows?[index] == nil { build?(current, index) }
                guard let row = current.lazyRows?[index] else { return nil }
                current = row
            } else {
                guard current.children.indices.contains(index) else { return nil }
                current = current.children[index]
            }
        }
        return current
    }
}
