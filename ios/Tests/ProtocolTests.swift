import XCTest

@testable import Deskwing

/// Same reference bytes as the Rust tests of `deskwing-protocol`.
final class ProtocolTests: XCTestCase {
    func testOutgoingMessages() {
        XCTAssertEqual(
            [UInt8](OutgoingMessage.hello(width: 2360, height: 1640, maxFPS: 60).encoded()),
            [0, 0, 0, 8, 0x01, 0, 1, 0x09, 0x38, 0x06, 0x68, 60])
        let point = TouchPoint(id: 3, phase: .up, x: 65535, y: 256)
        XCTAssertEqual(
            [UInt8](OutgoingMessage.touch([point]).encoded()),
            [0, 0, 0, 8, 0x10, 1, 3, 2, 0xFF, 0xFF, 1, 0])
        XCTAssertEqual(
            [UInt8](OutgoingMessage.frameAck(id: 258).encoded()),
            [0, 0, 0, 5, 0x11, 0, 0, 1, 2])
        XCTAssertEqual(
            [UInt8](OutgoingMessage.keyframeRequest.encoded()), [0, 0, 0, 1, 0x12])
        XCTAssertEqual(
            [UInt8](OutgoingMessage.appInfo(version: "0.3.0").encoded()),
            [0, 0, 0, 6, 0x13, 0x30, 0x2E, 0x33, 0x2E, 0x30])
        XCTAssertEqual([UInt8](OutgoingMessage.updateRequest.encoded()), [0, 0, 0, 1, 0x14])
    }

    func testIncomingMessages() throws {
        XCTAssertEqual(
            try IncomingMessage(body: Data([0x02, 0, 1, 1, 0x07, 0x80, 0x04, 0x38, 60])),
            .streamConfig(StreamConfig(version: 1, width: 1920, height: 1080, fps: 60)))
        XCTAssertEqual(
            try IncomingMessage(body: Data([0x03, 0, 0, 1, 2, 1, 0xAA, 0xBB])),
            .videoFrame(VideoFrame(id: 258, isKeyframe: true, data: Data([0xAA, 0xBB]))))
    }

    func testRejectsInvalidBodies() {
        for body: [UInt8] in [[], [0x7F], [0x02, 0], [0x03, 0, 0], [0x02, 0, 1, 9, 0, 1, 0, 1, 60]] {
            XCTAssertThrowsError(try IncomingMessage(body: Data(body)))
        }
    }
}
