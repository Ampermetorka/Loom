public enum UnaryOp: UInt8 { case not, neg }

public enum BinaryOp: UInt8 {
    case add, sub, mul, div, mod, eq, ne, lt, le, gt, ge, and, or, coalesce
}

public enum Builtin: UInt8, CaseIterable {
    case count, str, upper, lower, min, max, abs, round, floor, ceil, fixed, contains, join, l10n, plural, range, first, last, sum, sort, reverse, slice, filterEq, keys, trim, isEmpty, hex, compact, utf16, color, hsl, substring, padStart, padEnd, sin, cos, tan, atan2, pow, sqrt, random
    case unique, zip, chunk, split, replace, startsWith, endsWith, format, clamp, regexMatches
    case sha256, uuid, base64, base64Decode, formatNumber, formatCurrency, formatDate, relativeDate, formatFileSize, formatDuration, l10nPlural
    case jsonParse, jsonEncode, jsonDecode, dateParse, dateFormat, dateDayRange
    case mergeRecord, regexExtract, regexFindAll, parseInt, parseDouble
    case removeAt, indexOf, oklch, oklchToRGB, log
    case darker, lighter, mix
    case dateParts, shortTime, uses12HourClock, datePattern, formatPercent, currencyName, formatUnits
    case mixColors
    case bitAnd, bitOr, bitXor, shiftLeft, shiftRight, wrapMul, hash32
    case splitWhitespace, codepoints, fromCodepoints, emojiStripSkinTone, emojiWithSkinTone, emojiNormalize
    case formatCompactNumber
    case formatDatePattern
    case textRuns

    case capitalize, symbolAvailable, imageSize
    case percentEncode
    case placeDisc
    case luma
    case entries
    case keyLabel

    public var isInternal: Bool { self == .entries }
}

public enum EachOp: UInt8, CaseIterable {
    case map, filter, sum, sortBy, any, all, count, find, findIndex, minBy, maxBy, reduce, groupBy
}

public enum Instr: Hashable {
    case push(Value)
    case slot(Int32)
    case local(Int32)
    case field(String)
    case index
    case unary(UnaryOp)
    case binary(BinaryOp)
    case jump(Int32)
    case jumpIfFalse(Int32)
    case shortCircuit(BinaryOp, Int32)
    case call(Builtin, UInt8)
    case concat(UInt16)
    case makeList(UInt16)
    case makeRecord(LoomRecordLiteral)
    case host(Int32, UInt8)
    case apply(Int32, UInt8)
    case each(EachOp, Int32, UInt8)
    case frame(UInt8)
    case store(UInt8)

    public static func makeRecord(_ keys: [String]) -> Instr { .makeRecord(LoomRecordLiteral(keys)) }
}
