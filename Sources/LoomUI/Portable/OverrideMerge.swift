public enum LoomTextMerge {
    public static func unifiedDiff(from old: String, to new: String, name: String, limit: Int? = nil) -> String? {
        (try? LoomScreenResolver.answer(["op": "diff", "before": old, "after": new, "name": name, "limit": limit]))?["diff"] as? String
    }
}
