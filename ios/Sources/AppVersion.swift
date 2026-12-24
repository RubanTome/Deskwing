import Foundation

/// A version such as `0.3.0`.
struct AppVersion: Comparable {
    let text: String
    private let parts: [Int]

    /// Accepts the tags of GitHub, which start with a `v`.
    init?(_ text: String) {
        let text = text.hasPrefix("v") ? String(text.dropFirst()) : text
        let parts = text.split(separator: ".", omittingEmptySubsequences: false).map { Int($0) }
        guard parts.count == 3, !parts.contains(nil) else { return nil }
        self.text = text
        self.parts = parts.compactMap { $0 }
    }

    static func < (left: AppVersion, right: AppVersion) -> Bool {
        left.parts.lexicographicallyPrecedes(right.parts)
    }

    static func == (left: AppVersion, right: AppVersion) -> Bool {
        left.parts == right.parts
    }

    static let current: AppVersion = {
        #if DEBUG
            // Launch argument, to try updates: -DeskwingVersion 0.0.1
            if let text = UserDefaults.standard.string(forKey: "DeskwingVersion"),
                let version = AppVersion(text)
            {
                return version
            }
        #endif
        let text = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString")
        return (text as? String).flatMap(AppVersion.init) ?? AppVersion("0.0.0")!
    }()
}
