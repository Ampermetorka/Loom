import CLoomHost
import Foundation
import LoomCore

struct FieldSpeech {
    struct Box {
        let frame: CGRect
        let characters: [(x: Double, width: Double)]
    }

    let runs: LoomFieldTextRuns
    var boxes: [Box?] = []
    var selection: (anchor: LoomFieldTextRuns.Position, caret: LoomFieldTextRuns.Position)?

    func send() {
        for (index, run) in runs.runs.enumerated() {
            let box = boxes.indices.contains(index) ? boxes[index] : nil, frame = box?.frame ?? .zero
            let flags: UInt32 = (run.joinsPrevious ? 1 : 0) | (run.isBackwards ? 2 : 0) | (box == nil ? 0 : 4)
            loom_access_run(LoomAccessRun(x: Float(frame.minX), y: Float(frame.minY), w: Float(frame.width), h: Float(frame.height), flags: flags))
            var words = run.words[...]
            for (at, bytes) in run.characters.enumerated() {
                let startsWord = words.first.map(Int.init) == at, place = box?.characters[at]
                if startsWord { words.removeFirst() }
                loom_access_character(bytes, startsWord, Float(place?.x ?? 0), Float(place?.width ?? 0))
            }
        }
        guard let selection else { return }
        loom_access_selection(UInt32(selection.anchor.run), UInt32(selection.anchor.character), UInt32(selection.caret.run), UInt32(selection.caret.character))
    }

    func spots(_ choice: String) -> (anchor: FieldSpot, caret: FieldSpot)? {
        let numbers = choice.split(separator: " ").compactMap { Int($0) }
        func spot(_ at: Int) -> FieldSpot? {
            runs.offset(of: .init(run: numbers[at], character: numbers[at + 1])).map { FieldSpot(offset: $0.offset, line: $0.line) }
        }
        guard numbers.count == 4, let anchor = spot(0), let caret = spot(2) else { return nil }
        return (anchor, caret)
    }
}
