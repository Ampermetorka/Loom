#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import HostInput
import PlatformServices
import PlatformWindows

final class HostProxy: WindowsSystemProxyHost {
    static let system = WindowsSystemProxy(host: HostProxy())
    private static let settings = HostReplies<SystemProxySettings>()
    private static let proxies = HostReplies<String>()
    private static let observers: HostObservers = HostObservers(stop: { loom_proxy_observe(nil) })

    func currentUserProxyConfig() -> SystemProxySettings? {
        var settings: SystemProxySettings?
        loom_proxy_settings(Self.settings.add { settings = $0 }) { id, detects, script, proxy, bypass in
            let texts = [script, proxy, bypass].map { String(cString: $0) }.map { $0.isEmpty ? nil : $0 }
            HostProxy.settings.answer(id, SystemProxySettings(autoDetect: detects, autoConfigURL: texts[0], proxy: texts[1], proxyBypass: texts[2]))
        }
        return settings
    }

    func autoProxy(for url: String, autoDetect: Bool, autoConfigURL: String?) -> WindowsWinHTTPProxyResult? {
        var proxy: String?
        let id = Self.proxies.add { proxy = $0 }
        loom_proxy_automatic(id, url, autoDetect, autoConfigURL ?? "") { HostProxy.proxies.answer($0, String(cString: $1)) }
        Self.proxies.remove(id)
        return proxy.map { WindowsWinHTTPProxyResult(proxy: $0) }
    }

    func observeSettings(_ changed: @escaping () -> Void) -> PlatformObservation? {
        let observation = Self.observers.add(changed)
        loom_proxy_observe { HostProxy.observers.notify() }
        return observation
    }
}
#endif
