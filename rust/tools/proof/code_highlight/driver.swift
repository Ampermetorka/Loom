import Foundation
import LoomCompiler
import LoomGeometry

setvbuf(stdout, nil, _IOLBF, 0)

func hex(_ text: Substring) -> [UInt16] {
    if text == "-" { return [] }
    var bytes: [UInt8] = []
    var index = text.startIndex
    while index < text.endIndex {
        let next = text.index(index, offsetBy: 2)
        bytes.append(UInt8(text[index..<next], radix: 16)!)
        index = next
    }
    return Array(String(decoding: bytes, as: UTF8.self).utf16)
}

func dump(_ tokens: [LoomCodeToken]) -> String {
    var hash: UInt64 = 0xcbf29ce484222325
    for token in tokens {
        for byte in "\(token.kind.rawValue):\(token.range.location):\(token.range.length) ".utf8 { hash = (hash ^ UInt64(byte)) &* 0x100000001b3 }
    }
    return "\(tokens.count) \(String(hash, radix: 16))"
}

func list(_ tokens: [LoomCodeToken]) -> String { tokens.map { "\($0.kind.rawValue):\($0.range.location):\($0.range.length)" }.joined(separator: " ") }

var units: [UInt16] = []
var syntax = CodeTyping.Syntax.loom
var libraries: Set<String> = []
var pages = CodeTokenPages()
var highlight = CodeHighlight()
var lines = LineOffsetIndex()
let verbose = CommandLine.arguments.contains("--verbose")

func string(_ units: [UInt16]) -> String { String(decoding: units, as: UTF16.self) }

while let line = readLine() {
    let parts = line.split(separator: " ", omittingEmptySubsequences: false)
    switch parts[0] {
    case "S":
        syntax = parts[1] == "loom" ? .loom : parts[1] == "json" ? .json : .plain
        libraries = parts[2] == "-" ? [] : Set(parts[2].split(separator: ",").map(String.init))
        units = hex(parts[3])
        let text = string(units)
        pages = CodeTokenPages(text, syntax: syntax, libraries: libraries)
        highlight = CodeHighlight()
        lines = LineOffsetIndex()
        lines.rebuild(text)
        let all = highlight.repaintAll(text, length: units.count, syntax: syntax, libraries: libraries)
        print("A \(all.range.location) \(all.range.length) \(dump(all.tokens)) | \(dump(pages.tokens()))")
        if verbose { print("a \(list(all.tokens))") }
    case "E":
        let per = Int(parts[1])!, perLength = Int(parts[2])!, inserted = hex(parts[3])
        var at = per * units.count / 1000
        if at > 0, at < units.count, UTF16.isTrailSurrogate(units[at]), UTF16.isLeadSurrogate(units[at - 1]) { at -= 1 }
        var end = min(units.count, at + perLength * min(units.count, 400) / 1000)
        if end > at, end < units.count, UTF16.isTrailSurrogate(units[end]), UTF16.isLeadSurrogate(units[end - 1]) { end -= 1 }
        let old = NSRange(location: at, length: end - at), delta = inserted.count - old.length
        units.replaceSubrange(at..<end, with: inserted)
        let text = string(units)
        let change = pages.replace(old, with: inserted.count, in: text)
        print("C \(change.range.location) \(change.range.length) \(dump(change.tokens)) \(change.replaced.map { String($0.count) } ?? "-")")
        highlight.noteEdit(NSRange(location: at, length: inserted.count), changeInLength: delta, syntax: syntax)
        var repaint: CodeRepaint?
        if syntax == .json {
            repaint = highlight.repaintJSONEdit(text, length: units.count, syntax: syntax, lines: &lines)
        } else {
            repaint = highlight.repaintEdit(text, length: units.count, syntax: syntax, libraries: libraries)
        }
        if let repaint {
            print("R \(repaint.range.location) \(repaint.range.length) \(dump(repaint.tokens))")
        } else {
            let all = highlight.repaintAll(text, length: units.count, syntax: syntax, libraries: libraries)
            lines.rebuild(text)
            print("F \(all.range.location) \(all.range.length) \(dump(all.tokens))")
        }
        let whole = LoomCodeToken.classify(text, syntax: syntax, libraries: libraries)
        print("W \(dump(pages.tokens())) \(dump(whole)) \(pages.length)")
        if verbose { print("w \(list(pages.tokens()))\nk \(list(whole))") }
    default:
        break
    }
}
