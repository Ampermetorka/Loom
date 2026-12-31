import Foundation
import LoomCore
import LoomUI
@testable import LoomRenderer

/// The rows the page reports, read back as commands.
extension PageMenu.Row {
    var command: LoomEditCommand {
        (LoomEditCommand.editing + [.copyLink, .noGuesses, .ignoreSpelling, .learnSpelling]).first { $0.title { _ in nil } == title } ?? .guess(title)
    }
}

extension PageMenu {
    var selected: LoomEditCommand? { rows.first(where: \.selected)?.command }
    var enabled: Set<LoomEditCommand> { Set(rows.filter(\.enabled).map(\.command)) }
    func command(at p: CGPoint) -> LoomEditCommand? { rows.first { $0.frame.contains(p) && $0.enabled }?.command }
}

extension Screen {
    /// Presses and releases on a row of the open menu.
    func chooseRow(_ command: LoomEditCommand) {
        guard let row = openMenu?.rows.first(where: { $0.command == command }) else { return }
        let x = Value.double(Double(row.frame.midX)), y = Value.double(Double(row.frame.midY))
        tellEditMenu([.int(0), x, y, .int(1)])
        tellEditMenu([.int(1), x, y, .null, .bool(false)])
    }
}
