enum EditorChromeDocuments {
    static let consentGate = #"""
    state title = ""
    state detail = ""

    VStack(spacing: 10, alignment: .center) {
        Spacer()
        ZStack(alignment: .center) {
            Circle().frame(width: 56, height: 56).fill(.orangeSoft)
            Image("lock.shield").frame(width: 26, height: 26).color(.orange)
        }.frame(width: 56, height: 56)
        Text(title).font(size: 15, weight: .semibold).color(.text).textAlign(.center).frame(maxWidth: 360).id("consent.title")
        Text(detail).font(size: 12).color(.secondary).textAlign(.center).lineLimit(6).frame(maxWidth: 360).id("consent.detail")
        Button {
            Text("Review Permissions").font(size: 13, weight: .semibold).color(.accentText).padding(h: 16, v: 7)
        }.onTap { emit("review") }
            .background(.accent)
            .cornerRadius(8)
            .cursor("pointingHand")
            .accessibility("Review Permissions", role: "button")
            .id("consent.review")
            .margin(top: 6)
        Spacer()
    }.fillWidth().fillHeight().padding(24).background(.editorBg)
    """#
}
