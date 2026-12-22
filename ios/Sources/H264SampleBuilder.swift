import CoreMedia
import Foundation

/// Turns Annex B access units into sample buffers the system can decode.
struct H264SampleBuilder {
    enum BuildError: Error {
        /// No keyframe was received yet.
        case missingFormat
        case coreMedia(OSStatus)
    }

    private enum NALType {
        static let sps: UInt8 = 7
        static let pps: UInt8 = 8
        static let accessUnitDelimiter: UInt8 = 9
    }

    private(set) var format: CMVideoFormatDescription?

    mutating func sampleBuffer(from accessUnit: Data) throws -> CMSampleBuffer {
        var sps: Data?
        var pps: Data?
        // Same picture with each NAL unit prefixed by its length.
        var picture = Data(capacity: accessUnit.count + 64)
        for unit in Self.nalUnits(in: accessUnit) {
            switch unit[unit.startIndex] & 0x1F {
            case NALType.sps: sps = unit
            case NALType.pps: pps = unit
            case NALType.accessUnitDelimiter: break
            default:
                picture.append(bigEndian: UInt32(unit.count))
                picture.append(unit)
            }
        }
        if let sps, let pps {
            format = try Self.makeFormat(sps: sps, pps: pps)
        }
        guard let format else { throw BuildError.missingFormat }
        return try Self.makeSampleBuffer(picture, format: format)
    }

    /// Splits on `00 00 01` start codes, whose extra leading zero is dropped.
    static func nalUnits(in data: Data) -> [Data] {
        var starts: [Int] = []
        data.withUnsafeBytes { (bytes: UnsafeRawBufferPointer) in
            var index = 2
            while index < bytes.count {
                // Most bytes are above 1, which allows skipping three at a time.
                if bytes[index] > 1 {
                    index += 3
                } else if bytes[index] == 1, bytes[index - 1] == 0, bytes[index - 2] == 0 {
                    starts.append(index + 1)
                    index += 3
                } else {
                    index += 1
                }
            }
        }
        return starts.indices.compactMap { position in
            let start = starts[position]
            var end = position + 1 < starts.count ? starts[position + 1] - 3 : data.count
            // A NAL unit never ends with a zero byte.
            while end > start, data[data.startIndex + end - 1] == 0 {
                end -= 1
            }
            guard end > start else { return nil }
            return data.subdata(in: data.startIndex + start..<data.startIndex + end)
        }
    }

    private static func makeFormat(sps: Data, pps: Data) throws -> CMVideoFormatDescription {
        var format: CMVideoFormatDescription?
        let status = sps.withUnsafeBytes { (sps: UnsafeRawBufferPointer) in
            pps.withUnsafeBytes { (pps: UnsafeRawBufferPointer) in
                let sets = [
                    sps.bindMemory(to: UInt8.self).baseAddress!,
                    pps.bindMemory(to: UInt8.self).baseAddress!,
                ]
                return CMVideoFormatDescriptionCreateFromH264ParameterSets(
                    allocator: nil,
                    parameterSetCount: 2,
                    parameterSetPointers: sets,
                    parameterSetSizes: [sps.count, pps.count],
                    nalUnitHeaderLength: 4,
                    formatDescriptionOut: &format
                )
            }
        }
        guard status == noErr, let format else { throw BuildError.coreMedia(status) }
        return format
    }

    private static func makeSampleBuffer(
        _ picture: Data, format: CMVideoFormatDescription
    ) throws -> CMSampleBuffer {
        var block: CMBlockBuffer?
        var status = CMBlockBufferCreateWithMemoryBlock(
            allocator: nil,
            memoryBlock: nil,
            blockLength: picture.count,
            blockAllocator: nil,
            customBlockSource: nil,
            offsetToData: 0,
            dataLength: picture.count,
            flags: kCMBlockBufferAssureMemoryNowFlag,
            blockBufferOut: &block
        )
        guard status == noErr, let block else { throw BuildError.coreMedia(status) }
        status = picture.withUnsafeBytes {
            CMBlockBufferReplaceDataBytes(
                with: $0.baseAddress!, blockBuffer: block, offsetIntoDestination: 0,
                dataLength: picture.count)
        }
        guard status == noErr else { throw BuildError.coreMedia(status) }

        var sample: CMSampleBuffer?
        status = CMSampleBufferCreateReady(
            allocator: nil,
            dataBuffer: block,
            formatDescription: format,
            sampleCount: 1,
            sampleTimingEntryCount: 0,
            sampleTimingArray: nil,
            sampleSizeEntryCount: 1,
            sampleSizeArray: [picture.count],
            sampleBufferOut: &sample
        )
        guard status == noErr, let sample else { throw BuildError.coreMedia(status) }

        // Show each picture as soon as it is decoded, without any clock.
        if let attachments = CMSampleBufferGetSampleAttachmentsArray(
            sample, createIfNecessary: true) as? [NSMutableDictionary]
        {
            attachments.first?[kCMSampleAttachmentKey_DisplayImmediately as String] = true
        }
        return sample
    }
}
