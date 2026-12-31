import CoreMedia
import Foundation
import VideoToolbox

struct Display: Codable {
    let id: UInt32
    let width: Int
    let height: Int
}

/// The size of the images. The PC reads it before the first one.
struct Picture: Codable {
    static let rate = 60

    let width: Int
    let height: Int
    let display: UInt32
    let displays: [Display]

    init(_ displays: [Display], shown: UInt32, sharp: Bool) throws {
        guard let screen = displays.first(where: { $0.id == shown }), screen.width > 0,
            screen.height > 0
        else { throw Fault.display }
        // The PC refuses more pixels than that, or a longer side.
        let most = Double(sharp ? 3840 * 2160 : 2560 * 1440)
        let (across, down) = (Double(screen.width), Double(screen.height))
        let scale = min(1, 4096 / max(across, down), (most / (across * down)).squareRoot())
        // Video only knows even sizes.
        width = Int(across * scale / 2) * 2
        height = Int(down * scale / 2) * 2
        guard min(width, height) >= 64 else { throw Fault.display }
        display = shown
        self.displays = displays
    }

    var large: Bool { width * height > 3840 * 1080 }
    var bitrate: Int { min(60_000_000, max(8_000_000, width * height * (large ? 16 : 8))) }

    /// How many images can be on their way, by number and by weight. Beyond that, only the last
    /// one is kept, uncompressed: the PC sees a recent image rather than an old one.
    func allows(underWay: Int, unread: Int) -> Bool {
        let weight = 4 * bitrate / (8 * Self.rate)
        return underWay < (large ? 6 : 3) && (underWay < 2 || unread < weight)
    }
}

/// The form that Windows decodes: each part starts with 0, 0, 0, 1, and an image that needs no
/// other one starts with what is needed to read it.
func annexB(_ sample: CMSampleBuffer) throws -> (Kind, Data) {
    guard CMSampleBufferDataIsReady(sample), let block = CMSampleBufferGetDataBuffer(sample),
        let format = CMSampleBufferGetFormatDescription(sample)
    else { throw Fault.failed }
    let about = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
    let first = (about as? [[CFString: Any]])?.first
    let key = first?[kCMSampleAttachmentKey_NotSync] as? Bool != true
    var data = Data()
    if key {
        var count = 0
        var length: Int32 = 0
        guard
            CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                format, parameterSetIndex: 0, parameterSetPointerOut: nil,
                parameterSetSizeOut: nil, parameterSetCountOut: &count,
                nalUnitHeaderLengthOut: &length) == noErr, length == 4
        else { throw Fault.failed }
        for index in 0..<count {
            var bytes: UnsafePointer<UInt8>?
            var size = 0
            guard
                CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                    format, parameterSetIndex: index, parameterSetPointerOut: &bytes,
                    parameterSetSizeOut: &size, parameterSetCountOut: nil,
                    nalUnitHeaderLengthOut: nil) == noErr, let bytes
            else { throw Fault.failed }
            let set = UnsafeBufferPointer(start: bytes, count: size)
            data.append(contentsOf: [0, 0, 0, 1])
            data.append(contentsOf: OrderedH264.restricted(set) ?? Array(set))
        }
    }
    let size = CMBlockBufferGetDataLength(block)
    var parts = Data(count: size)
    try parts.withUnsafeMutableBytes { bytes in
        guard size > 4,
            CMBlockBufferCopyDataBytes(
                block, atOffset: 0, dataLength: size, destination: bytes.baseAddress!) == noErr
        else { throw Fault.failed }
        var place = 0
        while place < size {
            guard place + 4 <= size else { throw Fault.failed }
            let length = bytes[place..<place + 4].reduce(0) { $0 << 8 | Int($1) }
            guard length > 0, length <= size - place - 4 else { throw Fault.failed }
            bytes[place..<place + 4].copyBytes(from: [0, 0, 0, 1])
            place += 4 + length
        }
    }
    return (key ? .key : .delta, data + parts)
}

/// Compresses the images with the chip of the Mac, as fast as the PC reads them.
final class Encoder: @unchecked Sendable {
    /// Everything below belongs to it.
    let queue = DispatchQueue(label: "com.dendrostudios.dendro.remote.encode", qos: .userInteractive)
    let picture: Picture

    private let sending = DispatchQueue(
        label: "com.dendrostudios.dendro.remote.send", qos: .userInteractive)
    private let send: (Kind, Data) throws -> Void
    private let failed: (Fault) -> Void
    private var session: VTCompressionSession?
    private var latest: CVPixelBuffer?
    private var underWay = 0
    /// The weight of the images the PC has not read yet.
    private var unread: [Int] = []
    private var start: UInt64 = 0
    private var last: Int64 = -1

    init(
        _ picture: Picture, send: @escaping (Kind, Data) throws -> Void,
        failed: @escaping (Fault) -> Void
    ) throws {
        self.picture = picture
        self.send = send
        self.failed = failed
        let hardware = kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder
        let quick = kVTVideoEncoderSpecification_EnableLowLatencyRateControl
        // The quick one cannot keep up with the largest images.
        let ways = picture.large ? [[hardware: true]] : [[hardware: true, quick: true], [hardware: true]]
        for way in ways where session == nil {
            VTCompressionSessionCreate(
                allocator: nil, width: Int32(picture.width), height: Int32(picture.height),
                codecType: kCMVideoCodecType_H264, encoderSpecification: way as CFDictionary,
                imageBufferAttributes: nil, compressedDataAllocator: nil, outputCallback: nil,
                refcon: nil, compressionSessionOut: &session)
        }
        guard let session else { throw Fault.failed }
        let settings: [CFString: Any] = [
            kVTCompressionPropertyKey_ProfileLevel: kVTProfileLevel_H264_High_AutoLevel,
            kVTCompressionPropertyKey_RealTime: true,
            kVTCompressionPropertyKey_AllowFrameReordering: false,
            kVTCompressionPropertyKey_ExpectedFrameRate: Picture.rate,
            // Nothing gets lost on the way: whole images are only a precaution.
            kVTCompressionPropertyKey_MaxKeyFrameInterval: Picture.rate * 10,
            kVTCompressionPropertyKey_AverageBitRate: picture.bitrate,
        ]
        guard VTSessionSetProperties(session, propertyDictionary: settings as CFDictionary) == noErr,
            VTCompressionSessionPrepareToEncodeFrames(session) == noErr
        else {
            VTCompressionSessionInvalidate(session)
            throw Fault.failed
        }
    }

    func close() {
        queue.async { [self] in
            if let session { VTCompressionSessionInvalidate(session) }
            session = nil
            latest = nil
        }
    }

    /// The PC has read an image.
    func acknowledge() {
        queue.async { [self] in
            guard !unread.isEmpty else { return }
            unread.removeFirst()
            underWay -= 1
            flush()
        }
    }

    func submit(_ image: CVPixelBuffer) {
        dispatchPrecondition(condition: .onQueue(queue))
        latest = image
        flush()
    }

    private func flush() {
        guard let session, let image = latest,
            picture.allows(underWay: underWay, unread: unread.reduce(0, +))
        else { return }
        latest = nil
        let now = DispatchTime.now().uptimeNanoseconds
        if start == 0 { start = now }
        last = max(last + 1, Int64((now - start) / 1000))
        underWay += 1
        let status = VTCompressionSessionEncodeFrame(
            session, imageBuffer: image,
            presentationTimeStamp: CMTime(value: last, timescale: 1_000_000),
            duration: CMTime(value: 1, timescale: Int32(Picture.rate)), frameProperties: nil,
            infoFlagsOut: nil
        ) { [weak self] status, flags, sample in
            // In the order they come, without waiting for the next one to be compressed.
            self?.sending.async { self?.pass(status, flags, sample) }
        }
        if status != noErr { failed(.failed) }
    }

    private func pass(_ status: OSStatus, _ flags: VTEncodeInfoFlags, _ sample: CMSampleBuffer?) {
        if status == noErr && flags.contains(.frameDropped) {
            queue.async { [self] in
                underWay -= 1
                flush()
            }
            return
        }
        do {
            guard status == noErr, let sample else { throw Fault.failed }
            let (kind, data) = try annexB(sample)
            // Counted before the PC can say it has read it.
            let open = queue.sync {
                unread.append(data.count)
                return session != nil
            }
            if open { try send(kind, data) }
        } catch {
            failed(error as? Fault ?? .failed)
        }
    }
}
