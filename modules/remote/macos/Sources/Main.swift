import AppKit
import ScreenCaptureKit

/// Only one PC at a time. The system lets go of the lock when the app ends, however it ends.
private final class Lock {
    private let file: Int32

    init() throws {
        let folder = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        ).appendingPathComponent("Dendro Remote")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        file = open(folder.appendingPathComponent("screen.lock").path, O_WRONLY | O_CREAT | O_NOFOLLOW, 0o600)
        guard file >= 0 else { throw Fault.failed }
        guard flock(file, LOCK_EX | LOCK_NB) == 0 else {
            close(file)
            throw Fault.busy
        }
    }

    deinit { close(file) }
}

/// The screen of the Mac, shared with the PC from the first image to the last.
@MainActor private final class Sharing: NSObject {
    private let request: Request
    private let from: String
    private let wire: Wire
    private let pulse = DispatchQueue(label: "com.dendrostudios.dendro.remote.pulse")
    private var lock: Lock?
    private var indicator: Indicator?
    private var hands: Hands?
    private var encoder: Encoder?
    private var capture: Capture?
    private var awake: NSObjectProtocol?
    private var timer: Timer?
    private var display: UInt32 = 0
    private var bounds = CGRect.zero
    private var ended = false

    init(_ request: Request, from: String, wire: Wire) {
        self.request = request
        self.from = from
        self.wire = wire
    }

    func start() {
        DispatchQueue.global(qos: .userInitiated).async { [request, wire] in
            do {
                try request.authenticate(wire)
                Task { @MainActor in await self.begin() }
            } catch {
                self.fail(error)
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 20) {
            if self.timer == nil { self.end(.failed) }
        }
    }

    private func begin() async {
        do {
            guard !ended else { return }
            lock = try Lock()
            try Access.check(request)
            let (screen, picture) = try await Capture.choose(request)
            guard !ended else { return }
            display = picture.display
            bounds = CGDisplayBounds(display)
            // Shown before the first image leaves.
            indicator = try Indicator(control: request.control, from: from, display: display) {
                [weak self] in self?.end(.stopped)
            }
            if request.control { hands = Hands(bounds: bounds) }
            let encoder = try Encoder(picture, send: wire.send, failed: fail)
            self.encoder = encoder
            try wire.send(.picture, JSONEncoder().encode(picture))
            let capture = Capture(encoder, failed: fail)
            self.capture = capture
            try await capture.begin(screen)
            guard !ended else { return capture.stop() }
            awake = ProcessInfo.processInfo.beginActivity(
                options: [.userInitiated, .idleDisplaySleepDisabled], reason: "Dendro Remote")
            observe()
            let timer = Timer(timeInterval: 1, repeats: true) { [weak self] _ in
                Task { @MainActor in self?.check() }
            }
            RunLoop.main.add(timer, forMode: .common)
            self.timer = timer
            read()
        } catch {
            fail(error)
        }
    }

    private func observe() {
        let workspace = NSWorkspace.shared.notificationCenter
        for name in [
            NSWorkspace.willSleepNotification, NSWorkspace.screensDidSleepNotification,
            NSWorkspace.sessionDidResignActiveNotification, NSWorkspace.willPowerOffNotification,
        ] {
            workspace.addObserver(self, selector: #selector(locked), name: name, object: nil)
        }
        DistributedNotificationCenter.default().addObserver(
            self, selector: #selector(locked), name: Notification.Name("com.apple.screenIsLocked"),
            object: nil)
    }

    @objc private func locked() { end(.locked) }

    private func verify() throws {
        guard indicator?.visible == true else { throw Fault.stopped }
        guard CGDisplayIsActive(display) != 0, CGDisplayBounds(display) == bounds else {
            throw Fault.display
        }
        try Access.check(request)
    }

    private func check() {
        guard !ended else { return }
        do {
            try verify()
            pulse.async { [wire] in
                do { try wire.send(.pulse) } catch { self.fail(error) }
            }
        } catch {
            fail(error)
        }
    }

    private func read() {
        DispatchQueue.global(qos: .userInteractive).async { [wire] in
            do {
                let decoder = JSONDecoder()
                try wire.lines { line in
                    switch line {
                    case Data("ping".utf8): return
                    case Data("stop".utf8): throw Fault.closed
                    // One at a time, in the order they were made.
                    case Data("ack".utf8): DispatchQueue.main.sync { self.encoder?.acknowledge() }
                    default:
                        let input = try decoder.decode(Input.self, from: line)
                        try DispatchQueue.main.sync {
                            guard !self.ended, let hands = self.hands else { throw Fault.closed }
                            try self.verify()
                            try hands.apply(input)
                        }
                    }
                }
            } catch {
                self.fail(error)
            }
        }
    }

    nonisolated private func fail(_ error: Error) {
        DispatchQueue.main.async { self.end(error as? Fault ?? .failed) }
    }

    func release() {
        ended = true
        timer?.invalidate()
        hands?.release()
        hands = nil
        capture?.stop()
        encoder?.close()
        indicator?.hide()
        indicator = nil
        if let awake { ProcessInfo.processInfo.endActivity(awake) }
        awake = nil
        lock = nil
    }

    private func end(_ reason: Fault) {
        guard !ended else { return }
        // Here at once, even when the PC no longer answers.
        release()
        DispatchQueue.global(qos: .userInitiated).async { [wire] in
            if reason != .closed { try? wire.send(.problem, Data(reason.rawValue.utf8)) }
            wire.finish()
            DispatchQueue.main.async { NSApp.terminate(nil) }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { NSApp.terminate(nil) }
    }
}

@MainActor private final class Delegate: NSObject, NSApplicationDelegate {
    private var sharing: Sharing?
    private var rights: Rights?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let words = CommandLine.arguments
        guard words.count > 1, words[1] == "--session" else {
            rights = Rights()
            rights?.show()
            return
        }
        guard words.count == 7, let request = try? Request(Array(words[3...5])),
            let wire = try? connect(words[2])
        else { return NSApp.terminate(nil) }
        sharing = Sharing(request, from: words[6], wire: wire)
        sharing?.start()
    }

    func applicationWillTerminate(_ notification: Notification) { sharing?.release() }
}

@main struct Entry {
    @MainActor static func main() {
        signal(SIGPIPE, SIG_IGN)
        let words = CommandLine.arguments
        if words.count > 1 && words[1] == "--relay" {
            do {
                try relay(Request(Array(words[2...])))
            } catch {
                let reason = error as? Fault ?? .failed
                try? write(packet(.problem, Data(reason.rawValue.utf8)), to: STDOUT_FILENO)
                exit(1)
            }
            return
        }
        let app = NSApplication.shared
        let delegate = Delegate()
        app.setActivationPolicy(.accessory)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }
}
