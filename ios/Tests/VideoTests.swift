import VideoToolbox
import XCTest

@testable import Deskwing

final class VideoTests: XCTestCase {
    /// Keyframe produced by the Windows encoder: see `tests/pipeline.rs`.
    static func sampleKeyframe() throws -> Data {
        let url = Bundle(for: VideoTests.self).url(forResource: "quadrants", withExtension: "h264")
        return try Data(contentsOf: XCTUnwrap(url))
    }

    func testSplitsNALUnits() {
        let data = Data([0, 0, 0, 1, 0x67, 5, 0, 0, 1, 0x68, 6, 7, 0, 0, 0, 1, 0x65, 1, 0, 2])
        // A slice, whose indices do not start at zero.
        let slice = (Data([9, 9]) + data).dropFirst(2)
        for input in [data, slice] {
            XCTAssertEqual(
                H264SampleBuilder.nalUnits(in: input).map { [UInt8]($0) },
                [[0x67, 5], [0x68, 6, 7], [0x65, 1, 0, 2]])
        }
        XCTAssertTrue(H264SampleBuilder.nalUnits(in: Data()).isEmpty)
    }

    func testNeedsAKeyframeFirst() {
        var builder = H264SampleBuilder()
        XCTAssertThrowsError(try builder.sampleBuffer(from: Data([0, 0, 1, 0x41, 1])))
    }

    func testDecodesTheWindowsStreamWithTheRightColours() throws {
        var builder = H264SampleBuilder()
        let sample = try builder.sampleBuffer(from: Self.sampleKeyframe())
        let format = try XCTUnwrap(builder.format)
        let size = CMVideoFormatDescriptionGetDimensions(format)
        XCTAssertEqual([size.width, size.height], [640, 480])

        var session: VTDecompressionSession?
        let attributes = [
            kCVPixelBufferPixelFormatTypeKey: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        ]
        XCTAssertEqual(
            VTDecompressionSessionCreate(
                allocator: nil, formatDescription: format, decoderSpecification: nil,
                imageBufferAttributes: attributes as CFDictionary, outputCallback: nil,
                decompressionSessionOut: &session), noErr)
        var decoded: CVImageBuffer?
        let status = VTDecompressionSessionDecodeFrame(
            try XCTUnwrap(session), sampleBuffer: sample, flags: [], infoFlagsOut: nil
        ) { _, _, image, _, _ in decoded = image }
        XCTAssertEqual(status, noErr)
        let picture = try XCTUnwrap(decoded)

        CVPixelBufferLockBaseAddress(picture, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(picture, .readOnly) }
        func byte(plane: Int, column: Int, row: Int) -> Int {
            let base = CVPixelBufferGetBaseAddressOfPlane(picture, plane)!
            let stride = CVPixelBufferGetBytesPerRowOfPlane(picture, plane)
            return Int(base.load(fromByteOffset: row * stride + column, as: UInt8.self))
        }
        // BT.709 video range values of red, green, blue and white.
        for (x, y, expected) in [
            (160, 120, [63, 102, 240]), (480, 120, [173, 42, 26]),
            (160, 360, [32, 240, 118]), (480, 360, [235, 128, 128]),
        ] {
            let actual = [
                byte(plane: 0, column: x, row: y),
                byte(plane: 1, column: x, row: y / 2),
                byte(plane: 1, column: x + 1, row: y / 2),
            ]
            for (a, e) in zip(actual, expected) {
                XCTAssertEqual(a, e, accuracy: 3, "at \(x), \(y)")
            }
        }
    }

    func testNormalizesTouchesInsideThePicture() {
        let area = CGRect(x: 0, y: 100, width: 1000, height: 500)
        XCTAssertTrue(ScreenView.normalize(CGPoint(x: 0, y: 100), in: area) == (0, 0))
        XCTAssertTrue(ScreenView.normalize(CGPoint(x: 1000, y: 600), in: area) == (65535, 65535))
        XCTAssertTrue(ScreenView.normalize(CGPoint(x: -5, y: 9999), in: area) == (0, 65535))
    }
}
