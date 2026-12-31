#if os(Linux) || os(Windows)
import CLoomHost
import Foundation

public enum HostDesktopEntries {
    public static func register(executable: String, scheme: String, handlerFile: String, installedFile: String = "", handlerTitle: String,
                                shareFile: String = "", shareTitle: String = "", shareOption: String = "", shareMarker: String = "", shareIcon: String? = nil,
                                home: String = NSHomeDirectory()) {
        let texts = [executable, home, scheme, handlerFile, installedFile, handlerTitle, shareFile, shareTitle, shareOption, shareMarker].map { (text: String) in strdup(text)! }
        let icon = shareIcon.map { (text: String) in strdup(text)! }
        defer { (texts + [icon].compactMap { $0 }).forEach { free($0) } }
        var program = LoomDesktopProgram(executable: texts[0], home: texts[1], scheme: texts[2], handler_file: texts[3], installed_file: texts[4],
                                         handler_title: texts[5], share_file: texts[6], share_title: texts[7], share_option: texts[8],
                                         share_marker: texts[9], share_icon: icon)
        loom_desktop_register(&program)
    }

    @discardableResult
    public static func autostart(executable: String, file: String, title: String, on: Bool? = nil, home: String = NSHomeDirectory()) -> Bool {
        guard var wanted = on else { return loom_desktop_autostart(executable, home, file, title, nil) }
        return loom_desktop_autostart(executable, home, file, title, &wanted)
    }
}
#endif
