import UIKit

/// A version of the app published on GitHub.
struct Update: Equatable {
    let version: AppVersion
    let address: URL

    private struct Release: Decodable {
        struct Asset: Decodable {
            let name: String
            let browser_download_url: URL
        }

        let tag_name: String
        let assets: [Asset]
    }

    enum CheckError: Error {
        case unexpectedAnswer
    }

    private static let latest = URL(
        string: "https://api.github.com/repos/RubanTome/Deskwing/releases/latest")!
    private static let downloads = "https://github.com/RubanTome/Deskwing/releases/download/"
    /// Apps that can sign and install another one on the iPad itself.
    private static let installers = ["sidestore", "altstore"]

    /// Returns `nil` when the app is up to date, or when GitHub is still
    /// building its new version.
    static func check() async throws -> Update? {
        var request = URLRequest(url: latest, timeoutInterval: 20)
        request.cachePolicy = .reloadIgnoringLocalCacheData
        let (data, response) = try await URLSession.shared.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else {
            throw CheckError.unexpectedAnswer
        }
        return try newer(in: data, than: .current)
    }

    static func newer(in data: Data, than current: AppVersion) throws -> Update? {
        let release = try JSONDecoder().decode(Release.self, from: data)
        guard let version = AppVersion(release.tag_name) else { throw CheckError.unexpectedAnswer }
        guard version > current,
            let asset = release.assets.first(where: { $0.name == "Deskwing.ipa" })
        else { return nil }
        guard asset.browser_download_url.absoluteString.hasPrefix(downloads) else {
            throw CheckError.unexpectedAnswer
        }
        return Update(version: version, address: asset.browser_download_url)
    }

    /// Link that installs the update without the PC, when an app here can.
    @MainActor
    var installLink: URL? {
        for installer in Self.installers {
            if let link = link(to: installer), UIApplication.shared.canOpenURL(link) {
                return link
            }
        }
        return nil
    }

    func link(to installer: String) -> URL? {
        var link = URLComponents()
        link.scheme = installer
        link.host = "install"
        link.queryItems = [URLQueryItem(name: "url", value: address.absoluteString)]
        return link.url
    }
}
