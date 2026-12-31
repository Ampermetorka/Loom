public enum MetalGlassLook {
    public static func isGlass(_ backdrop: Value) -> Bool {
        guard case let .record(fields) = backdrop, fields["material"]?.text == "glass" else { return false }
        return fields["look"]?.text != "baked" && fields["forceBlur"]?.isTruthy != true
    }

    public static func isBaked(_ backdrop: Value) -> Bool {
        guard case let .record(fields) = backdrop, fields["material"]?.text == "glass" else { return false }
        return fields["look"]?.text == "baked"
    }
}
