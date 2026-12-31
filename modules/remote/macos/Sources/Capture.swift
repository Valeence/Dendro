import ApplicationServices
import CoreMedia
import ScreenCaptureKit

enum Access {
    static var recording: Bool { CGPreflightScreenCaptureAccess() }
    static var control: Bool { AXIsProcessTrusted() && CGPreflightPostEventAccess() }

    static var unlocked: Bool {
        guard let session = CGSessionCopyCurrentDictionary() as? [String: Any] else { return false }
        return session[kCGSessionUserIDKey as String] as? UInt32 == getuid()
            && session[kCGSessionOnConsoleKey as String] as? Bool == true
            && session[kCGSessionLoginDoneKey as String] as? Bool == true
            && session["CGSSessionScreenIsLocked"] as? Bool != true
    }

    static func check(_ request: Request) throws {
        guard unlocked else { throw Fault.locked }
        guard recording else { throw Fault.recording }
        guard control || !request.control else { throw Fault.accessibility }
    }
}

/// The images of one screen, as macOS draws them.
final class Capture: NSObject, SCStreamOutput, SCStreamDelegate {
    private var stream: SCStream?
    private let encoder: Encoder
    private let failed: (Fault) -> Void

    init(_ encoder: Encoder, failed: @escaping (Fault) -> Void) {
        self.encoder = encoder
        self.failed = failed
    }

    static func choose(_ request: Request) async throws -> (SCDisplay, Picture) {
        let content = try await SCShareableContent.excludingDesktopWindows(
            false, onScreenWindowsOnly: true)
        let wanted = request.display == 0 ? CGMainDisplayID() : request.display
        guard let chosen = content.displays.first(where: { $0.displayID == wanted }) else {
            throw Fault.display
        }
        let displays = content.displays.prefix(16).map { display in
            // In pixels, not in the points of macOS.
            let filter = SCContentFilter(display: display, excludingWindows: [])
            let scale = CGFloat(filter.pointPixelScale)
            let bounds = CGDisplayBounds(display.displayID)
            return Display(
                id: display.displayID, width: Int((bounds.width * scale).rounded()),
                height: Int((bounds.height * scale).rounded()))
        }
        return (chosen, try Picture(displays, shown: wanted, sharp: request.sharp))
    }

    func begin(_ display: SCDisplay) async throws {
        let config = SCStreamConfiguration()
        config.width = encoder.picture.width
        config.height = encoder.picture.height
        config.minimumFrameInterval = CMTime(value: 1, timescale: Int32(Picture.rate))
        config.queueDepth = 3
        config.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        config.colorMatrix = kCVImageBufferYCbCrMatrix_ITU_R_709_2
        config.colorSpaceName = CGColorSpace.sRGB
        config.showsCursor = true
        config.scalesToFit = true
        config.capturesAudio = false
        let filter = SCContentFilter(display: display, excludingWindows: [])
        let stream = SCStream(filter: filter, configuration: config, delegate: self)
        try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: encoder.queue)
        self.stream = stream
        try await stream.startCapture()
    }

    func stop() {
        stream?.stopCapture(completionHandler: { _ in })
        stream = nil
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) { failed(.failed) }

    func stream(
        _ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
        of type: SCStreamOutputType
    ) {
        guard type == .screen, sample.isValid,
            let about = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]],
            let status = (about.first?[.status] as? Int).flatMap(SCFrameStatus.init)
        else { return }
        switch status {
        case .complete:
            if let image = CMSampleBufferGetImageBuffer(sample) { encoder.submit(image) }
        case .blank, .suspended, .stopped:
            failed(.locked)
        default: break
        }
    }
}
