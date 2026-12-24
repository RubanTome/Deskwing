import XCTest

@testable import Deskwing

final class UpdateTests: XCTestCase {
    private func release(_ tag: String, _ file: String, host: String = "github.com") -> Data {
        let address = "https://\(host)/RubanTome/Deskwing/releases/download/\(tag)/\(file)"
        return Data(
            #"{"tag_name":"\#(tag)","assets":[{"name":"\#(file)","browser_download_url":"\#(address)"}]}"#
                .utf8)
    }

    func testVersions() {
        XCTAssertGreaterThan(AppVersion("v0.10.0")!, AppVersion("0.9.1")!)
        XCTAssertEqual(AppVersion("v0.3.0"), AppVersion("0.3.0"))
        for text in ["", "1", "1.0", "1.0.x", "1..0", "latest"] {
            XCTAssertNil(AppVersion(text), text)
        }
    }

    func testOnlyOffersNewerVersions() throws {
        let current = AppVersion("0.3.0")!
        XCTAssertNil(try Update.newer(in: release("v0.3.0", "Deskwing.ipa"), than: current))
        XCTAssertEqual(
            try Update.newer(in: release("v0.4.0", "Deskwing.ipa"), than: current)?.version.text,
            "0.4.0")
        // The iPad app is published after the PC one.
        XCTAssertNil(try Update.newer(in: release("v0.4.0", "Deskwing-Setup.exe"), than: current))
    }

    func testRefusesUnexpectedAnswers() {
        let current = AppVersion("0.3.0")!
        for data in [
            Data("{}".utf8), release("latest", "Deskwing.ipa"),
            release("v0.4.0", "Deskwing.ipa", host: "example.com"),
        ] {
            XCTAssertThrowsError(try Update.newer(in: data, than: current))
        }
    }

    func testInstallLink() throws {
        let update = try XCTUnwrap(
            Update.newer(in: release("v0.4.0", "Deskwing.ipa"), than: AppVersion("0.3.0")!))
        let link = try XCTUnwrap(update.installLink(with: "sidestore"))
        XCTAssertTrue(link.absoluteString.hasPrefix("sidestore://install?url=https:"))
        let query = URLComponents(url: link, resolvingAgainstBaseURL: false)?.queryItems
        XCTAssertEqual(query?.first?.value, update.address.absoluteString)
    }
}
