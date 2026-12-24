import Foundation

/// Swift side of `docs/protocol.md`. Keep in sync with `deskwing-protocol`.
enum Wire {
    static let version: UInt16 = 1
    /// From this version, given in `StreamConfig`, the PC understands
    /// `appInfo` and `updateRequest`.
    static let updatesVersion: UInt16 = 2
    static let port: UInt16 = 7891
    static let prefixLength = 4
    static let maxBodyLength = 16 * 1024 * 1024
    static let codecH264: UInt8 = 1
}

struct TouchPoint: Equatable {
    enum Phase: UInt8 {
        case down, move, up, cancel
    }

    var id: UInt8
    var phase: Phase
    var x: UInt16
    var y: UInt16
}

/// Messages sent to the PC.
enum OutgoingMessage {
    case hello(width: UInt16, height: UInt16, maxFPS: UInt8)
    case touch([TouchPoint])
    case frameAck(id: UInt32)
    case keyframeRequest
    case appInfo(version: String)
    case updateRequest

    /// Serialised message, length prefix included.
    func encoded() -> Data {
        var body = Data()
        switch self {
        case let .hello(width, height, maxFPS):
            body.append(0x01)
            body.append(bigEndian: Wire.version)
            body.append(bigEndian: width)
            body.append(bigEndian: height)
            body.append(maxFPS)
        case let .touch(points):
            body.append(0x10)
            body.append(UInt8(points.count))
            for point in points {
                body.append(point.id)
                body.append(point.phase.rawValue)
                body.append(bigEndian: point.x)
                body.append(bigEndian: point.y)
            }
        case let .frameAck(id):
            body.append(0x11)
            body.append(bigEndian: id)
        case .keyframeRequest:
            body.append(0x12)
        case let .appInfo(version):
            body.append(0x13)
            body.append(contentsOf: version.utf8)
        case .updateRequest:
            body.append(0x14)
        }
        var message = Data()
        message.append(bigEndian: UInt32(body.count))
        message.append(body)
        return message
    }
}

struct StreamConfig: Equatable {
    var version: UInt16
    var width: UInt16
    var height: UInt16
    var fps: UInt8
}

struct VideoFrame: Equatable {
    var id: UInt32
    var isKeyframe: Bool
    /// H.264 access unit in Annex B format.
    var data: Data
}

/// Messages received from the PC.
enum IncomingMessage: Equatable {
    case streamConfig(StreamConfig)
    case videoFrame(VideoFrame)

    enum ParseError: Error {
        case truncated
        case trailingBytes
        case unknownType(UInt8)
        case unknownCodec(UInt8)
    }

    /// Parses a message body, without its length prefix.
    init(body: Data) throws {
        var reader = ByteReader(body)
        let type: UInt8 = try reader.read()
        switch type {
        case 0x02:
            let version: UInt16 = try reader.read()
            let codec: UInt8 = try reader.read()
            guard codec == Wire.codecH264 else { throw ParseError.unknownCodec(codec) }
            let config = StreamConfig(
                version: version,
                width: try reader.read(),
                height: try reader.read(),
                fps: try reader.read()
            )
            guard reader.remaining.isEmpty else { throw ParseError.trailingBytes }
            self = .streamConfig(config)
        case 0x03:
            let id: UInt32 = try reader.read()
            let flags: UInt8 = try reader.read()
            self = .videoFrame(
                VideoFrame(id: id, isKeyframe: flags & 1 != 0, data: reader.remaining))
        default:
            throw ParseError.unknownType(type)
        }
    }
}

private struct ByteReader {
    private(set) var remaining: Data

    init(_ data: Data) {
        remaining = data
    }

    mutating func read<T: FixedWidthInteger>() throws -> T {
        let size = MemoryLayout<T>.size
        guard remaining.count >= size else { throw IncomingMessage.ParseError.truncated }
        defer { remaining = remaining.dropFirst(size) }
        return remaining.prefix(size).reduce(0) { $0 << 8 | T($1) }
    }
}

extension Data {
    mutating func append<T: FixedWidthInteger>(bigEndian value: T) {
        Swift.withUnsafeBytes(of: value.bigEndian) { append(contentsOf: $0) }
    }
}
