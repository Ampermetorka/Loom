import CLoomHost
import Foundation
import LoomCore
import LoomGeometry

struct EditMenu {
    final class Panel: Sendable {}

    typealias Command = LoomEditCommand

    struct Misspelling {
        let range: Range<Int>
        let word: String
        let guesses: [String]

        var commands: [Command] { (guesses.isEmpty ? [.noGuesses] : guesses.map(Command.guess)) + [.ignoreSpelling, .learnSpelling] }
    }

    static let width = 160.0
    static let widest = 320.0
    static let row = 26.0
    static let lowestRow = 16.0
    static let inset = 5.0
    static let side = 10.0
    static let gap = 9.0
    static let spellingHeight = Double(Command.editing.count + 2) * row + gap * 4 + inset * 2
    static let corner = 8.0

    let panel = Panel()
    let enabled: Set<Command>
    let frame: CGRect
    let anchor: CGPoint
    let rightToLeft: Bool
    let misspelling: Misspelling?
    weak var owner: Screen?
    let rows: [(command: Command, title: String, frame: CGRect)]
    var selected: Command?
    var pressedInside = false
    fileprivate var opened: Double?
    fileprivate var closed: Double?
    private var keyboard = LoomMenuKeyboard(submenus: true)
    private(set) var copied: String?

    var isReady: Bool { !enabled.isEmpty }

    init(at p: CGPoint, copying text: String, link: Bool, on screen: Screen) {
        let command = link ? Command.copyLink : .copy
        self.init(at: p, commands: [command], enabled: [command], on: screen)
        copied = text
    }

    init(at p: CGPoint, commands: [Command] = Command.editing, enabled: Set<Command>, misspelling: Misspelling? = nil, on screen: Screen) {
        let type = screen.type, face = type.palette.face(.init()), widest = commands.map { Double(type.line($0.title(screen.localized), face, .clear).size.width) }.max() ?? 0
        self.init(at: p, commands: commands, enabled: enabled, width: min(Self.widest, max(Self.width, widest.rounded(.up) + Self.inset * 2 + Self.side * 2)), misspelling: misspelling,
                  in: screen.top.size, localized: screen.localized, rightToLeft: screen.rightToLeft)
    }

    init(at p: CGPoint, commands: [Command] = Command.editing, enabled: Set<Command>, width: Double = Self.width, misspelling: Misspelling? = nil, in size: CGSize,
         localized: (String) -> String? = { _ in nil }, rightToLeft: Bool = false) {
        self.rightToLeft = rightToLeft
        (self.enabled, self.misspelling) = (enabled, misspelling)
        let width = min(width, Double(size.width)), gaps = Double(commands.dropFirst().filter(\.opensGroup).count) * Self.gap
        let row = min(Self.row, max(Self.lowestRow, (Double(size.height) - gaps - Self.inset * 2) / Double(commands.count)))
        var y = Self.inset
        let places = commands.map { command -> (Command, Double) in
            if command.opensGroup, command != commands.first { y += Self.gap }
            defer { y += row }
            return (command, y)
        }
        let height = y + Self.inset
        let before = p.x - CGFloat(width)
        let origin = CGPoint(x: rightToLeft && before >= 0 ? before : LoomMenuPlacement.fit(p.x, length: CGFloat(width), limit: size.width),
                             y: LoomMenuPlacement.fit(p.y, length: CGFloat(height), limit: size.height))
        frame = CGRect(origin: origin, size: CGSize(width: width, height: height))
        anchor = CGPoint(x: min(max(p.x, frame.minX), frame.maxX), y: min(max(p.y, frame.minY), frame.maxY))
        rows = places.map { ($0, $0.title(localized), CGRect(x: Double(origin.x) + Self.inset, y: Double(origin.y) + $1, width: width - Self.inset * 2, height: row)) }
    }

    func command(at p: CGPoint) -> Command? { rows.first { $0.frame.contains(p) && enabled.contains($0.command) }?.command }

    private var entries: [LoomMenuEntry] { rows.map { LoomMenuEntry(title: $0.title, enabled: enabled.contains($0.command)) } }
    private var selectedRow: Int? { rows.firstIndex { $0.command == selected } }

    mutating func press(_ press: LoomMenuKeyPress) -> LoomMenuKeyboard.Action {
        if press.key == "space" { return .consume }
        let action = keyboard.press(press, entries: entries, selected: selectedRow)
        if case let .select(row) = action { selected = row.map { rows[$0].command } }
        return action
    }

    mutating func type(_ text: String, at time: Double) {
        if case let .search(row?) = keyboard.type(text, at: time, entries: entries, selected: selectedRow) { selected = rows[row].command }
    }

    func accessNodes(for screen: Screen) -> [Access.Node] {
        rows.enumerated().map { index, row in
            Access.Node(element: screen.runtime.root, screen: screen, part: UInt32(index), role: .menuItem, frame: screen.placement.bounds(row.frame), label: row.title,
                        enabled: enabled.contains(row.command), focused: selected == row.command, allowed: .press, panel: panel) { [weak screen] action, _, _ in
                if action == .press { screen?.choose(row.command) }
            }
        }
    }

    mutating func open(at time: Double) { opened = opened ?? time }
    mutating func close(at time: Double) { closed = closed ?? time }

    func pose(at time: Double, still: Bool) -> (scale: Double, opacity: Double, radius: Double, isMoving: Bool)? {
        guard isReady else { return nil }
        return LoomMenuBubble.pose(opened: opened, closed: closed, at: time, still: still, restingRadius: CGFloat(Self.corner), size: frame.size)
    }
}

extension Painter {
    func editMenus(on canvas: Canvas) {
        closingMenu?.close(at: time)
        menu?.open(at: time)
        if let closingMenu {
            if closingMenu.pose(at: time, still: reducesMotion || PressFades.areInstant) == nil { self.closingMenu = nil }
            else if let closed = closingMenu.closed { again(max(0, closed + LoomMenuBubble.fadeDuration - time)) }
        }
    }

    var menuRows: (menus: [LoomHostEditMenu], rows: [LoomHostEditRow], titles: [UInt8]) {
        var menus: [LoomHostEditMenu] = [], rows: [LoomHostEditRow] = [], titles: [UInt8] = []
        for menu in [closingMenu, menu].compactMap({ $0 }) where menu.isReady {
            let frame = menu.frame, palette = (menu.owner?.type ?? type).palette
            let text = palette.ink(.token("text"), "text")
            menus.append(LoomHostEditMenu(x: Double(frame.minX), y: Double(frame.minY), width: Double(frame.width), height: Double(frame.height),
                anchor_x: Double(menu.anchor.x), anchor_y: Double(menu.anchor.y), opened: menu.opened ?? .nan, closed: menu.closed ?? .nan, now: time,
                text: text.packed, disabled: text.faded(0.35).packed, card: palette.ink(.token("card"), "card").packed,
                separator: palette.ink(.token("separator"), "separator").packed, accent: palette.ink(.token("accent"), "accent").packed,
                count: menu.rows.count, rtl: menu.rightToLeft, still: reducesMotion || PressFades.areInstant))
            for (command, title, frame) in menu.rows {
                rows.append(LoomHostEditRow(x: Double(frame.minX), y: Double(frame.minY), width: Double(frame.width), height: Double(frame.height),
                    length: title.utf8.count, enabled: menu.enabled.contains(command), selected: menu.selected == command, group: command.opensGroup))
                titles += title.utf8
            }
        }
        return (menus, rows, titles)
    }
}

extension Screen {
    var top: Screen { enclosing?.top ?? self }

    public func anchorRect(id: String) -> CGRect? {
        func find(_ e: Element) -> Element? {
            if e.style.hidden { return nil }
            if e.style.id == id { return e }
            for c in e.children where e.hostsChosenAlternative(c) {
                if let hit = find(c) { return hit }
            }
            return nil
        }
        guard let target = find(runtime.root) else { return nil }
        return layer(target).then(placement).bounds(CGRect(origin: .zero, size: target.layerFrame.size))
    }

    public func makeWay() {
        settlePress()
        hideTooltips()
        closeEditMenus()
    }

    func closeStaleMenu() {
        let active = Screen.isWindowActive(), left = wasActive && !active
        wasActive = active
        if left {
            closeEditMenus()
            cancelTabs()
        }
        if let menu = painter.menu, menu.owner.map(contains) != true { closeEditMenus() }
    }

    private func cancelTabs() {
        _ = cancelTabSelection()
        nestedScreens.forEach { $0.cancelTabs() }
    }

    func closeEditMenus() {
        guard painter.menu != nil else { return }
        painter.menu = nil
        requestHostFrame(162)
    }

    private func contains(_ screen: Screen) -> Bool { screen === self || nestedScreens.contains { $0.contains(screen) } }
}
