import CoreVideo
import CryptoKit
import Foundation

func hex(_ text: String) -> Data {
    let digits = Array(text)
    return Data(stride(from: 0, to: digits.count, by: 2).map { UInt8(String(digits[$0...$0 + 1]), radix: 16)! })
}

/// Nothing here looks at the screen or touches the mouse and the keyboard.
@main struct Tests {
    static func check(_ condition: Bool, _ name: String) {
        guard condition else {
            print("FAILED: \(name)")
            exit(1)
        }
    }

    static func main() throws {
        requests()
        try proofs()
        try pictures()
        try inputs()
        order()
        try wires()
        try images(CommandLine.arguments.dropFirst().first)
        print("All good.")
    }

    static func requests() {
        check((try? Request(["smooth", "view", "0"])) != nil, "a request")
        for words in [
            [], ["smooth", "view"], ["fast", "view", "0"], ["sharp", "test", "0"],
            ["sharp", "view", "01"], ["sharp", "view", "-1"], ["sharp", "view", "0", "1"],
        ] {
            check((try? Request(words)) == nil, "refused: \(words)")
        }
    }

    /// The same key, line and signature are in the tests of the module.
    static func proofs() throws {
        let key = try Curve25519.Signing.PrivateKey(rawRepresentation: Data(repeating: 7, count: 32))
        let shown = key.publicKey.rawRepresentation
        let blob = Data([0, 0, 0, 11]) + Data("ssh-ed25519".utf8) + Data([0, 0, 0, 32]) + shown
        let limits = "from=\"10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10,169.254.0.0/16,fc00::/7\",restrict,pty"
        let line = "\(limits) ssh-ed25519 \(blob.base64EncodedString()) dendro-remote"
        let request = try Request(["sharp", "control", "3"])
        let challenge = Data(repeating: 9, count: 32)
        let proof = hex(
            "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c"
                + "95e089f9120086988d988ea96f5a46865c9c6ee264fafeabd85deac1b06ea3a6"
                + "1e3f288c2347d9ca23c4b493db7374a35ae3d3ff061943a4df8ecf2805961b09")
        func accepts(_ allowed: String, _ request: Request = request, _ challenge: Data = challenge) -> Bool {
            request.accepts(proof, challenge: challenge, allowed: Data(allowed.utf8))
        }
        check(accepts("ssh-ed25519 AAAA other\n\(line)\n"), "the key of the PC")
        check(!accepts(""), "a key taken away")
        check(!accepts("# \(line)"), "a key turned off")
        check(!accepts("ssh-ed25519 \(blob.base64EncodedString()) dendro-remote"), "a key without limits")
        check(!accepts(line, request, Data(repeating: 8, count: 32)), "an old proof")
        check(!accepts(line, try Request(["sharp", "view", "3"])), "a proof for something else")
        check(!request.accepts(proof.prefix(95), challenge: challenge, allowed: Data(line.utf8)), "half a proof")
    }

    static func pictures() throws {
        for (width, height, smooth, sharp) in [
            (3840, 2160, (2560, 1440), (3840, 2160)), (1440, 2560, (1440, 2560), (1440, 2560)),
            (1280, 720, (1280, 720), (1280, 720)), (6016, 3384, (2560, 1440), (3840, 2160)),
            (5120, 1440, (3620, 1018), (4096, 1152)), (1920, 1080, (1920, 1080), (1920, 1080)),
        ] {
            for (quality, expected) in [(false, smooth), (true, sharp)] {
                let screen = Display(id: 4, width: width, height: height)
                let picture = try Picture([screen], shown: 4, sharp: quality)
                check(picture.width == expected.0 && picture.height == expected.1, "\(width) x \(height): \(picture.width) x \(picture.height)")
                check(picture.width * picture.height <= (quality ? 3840 * 2160 : 2560 * 1440), "too many pixels")
                check((8_000_000...60_000_000).contains(picture.bitrate), "bitrate")
                check(picture.allows(underWay: 1, unread: .max), "one image is always on its way")
                check(!picture.allows(underWay: 6, unread: 0), "too many images")
                check(!picture.allows(underWay: 2, unread: 4_000_000), "too heavy")
            }
        }
        check((try? Picture([], shown: 0, sharp: true)) == nil, "no screen")
        check((try? Picture([Display(id: 1, width: 9000, height: 100)], shown: 1, sharp: true)) == nil, "a strip")
    }

    static func inputs() throws {
        var events: [CGEvent] = []
        let hands = Hands(bounds: CGRect(x: -100, y: 50, width: 101, height: 201)) { events.append($0) }
        func act(_ text: String) throws {
            try hands.apply(JSONDecoder().decode(Input.self, from: Data(text.utf8)))
        }
        try act(#"{"k":"move","x":0.5,"y":1.0}"#)
        check(events.last?.location == CGPoint(x: -50, y: 250), "a place")
        try act(#"{"k":"down","x":0,"y":0,"b":0,"n":2}"#)
        check(events.last?.getIntegerValueField(.mouseEventClickState) == 2, "a double click")
        try act(#"{"k":"move","x":1,"y":1}"#)
        check(events.last?.type == .leftMouseDragged, "a drag")
        try act(#"{"k":"key","code":55,"pressed":true,"again":false}"#)
        check(events.last?.type == .flagsChanged, "a modifier")
        try act(#"{"k":"key","code":8,"pressed":true,"again":false}"#)
        check(events.last?.flags.contains(.maskCommand) == true, "a shortcut")
        try act(#"{"k":"text","text":"é"}"#)
        check(events.last?.flags.contains(.maskCommand) == false, "a letter alone")
        try act(#"{"k":"release"}"#)
        let last = events.suffix(3).map(\.type)
        check(last.contains(.leftMouseUp) && last.contains(.keyUp) && last.contains(.flagsChanged), "all let go")
        let count = events.count
        try act(#"{"k":"release"}"#)
        try act(#"{"k":"key","code":8,"pressed":false}"#)
        check(events.count == count, "nothing left to let go")
        for bad in [
            #"{"k":"move","x":2,"y":0}"#, #"{"k":"move"}"#, #"{"k":"down","x":0,"y":0,"b":3,"n":1}"#,
            #"{"k":"key","code":127,"pressed":true}"#, #"{"k":"text","text":"\n"}"#, #"{"k":"other"}"#,
            #"{"k":"scroll","x":0,"y":0,"dx":0,"dy":2001}"#,
        ] {
            check((try? act(bad)) == nil, "refused: \(bad)")
        }
        check(events.count == count, "nothing done")
    }

    static func order() {
        func restricted(_ bytes: [UInt8]) -> [UInt8]? {
            bytes.withUnsafeBufferPointer { OrderedH264.restricted($0) }
        }
        let before: [UInt8] = [39, 100, 0, 52, 172, 86, 128, 40, 0, 181, 144]
        let after: [UInt8] = [39, 100, 0, 52, 172, 86, 128, 40, 0, 181, 160, 27, 65, 16, 141, 64]
        check(restricted(before) == after, "the order is said")
        check(restricted(after) == nil, "once only")
        check(restricted([104, 238, 60, 176]) == nil, "nothing else is changed")
    }

    static func wires() throws {
        var files: [Int32] = [0, 0]
        check(socketpair(AF_UNIX, SOCK_STREAM, 0, &files) == 0, "a pair")
        let wire = Wire(files[0])
        try wire.send(.pulse)
        try wire.send(.problem, Data("busy".utf8))
        var bytes = [UInt8](repeating: 0, count: 14)
        check(read(files[1], &bytes, 14) == 14, "the packets")
        check(bytes == [72, 0, 0, 0, 0, 69, 0, 0, 0, 4] + Array("busy".utf8), "their form")
        try write(Data("ack\nping\nst".utf8), to: files[1])
        close(files[1])
        var lines: [String] = []
        check((try? wire.lines { lines.append(String(decoding: $0, as: UTF8.self)) }) == nil, "the end")
        check(lines == ["ack", "ping"], "whole lines only")
    }

    /// Compresses images that move, reads them back as the PC does, and can keep them in a file.
    static func images(_ file: String?) throws {
        for sharp in [false, true] {
            let picture = try Picture([Display(id: 1, width: 3840, height: 2160)], shown: 1, sharp: sharp)
            let lock = NSLock()
            var received: [(Kind, Data)] = []
            let arrived = DispatchSemaphore(value: 0)
            let encoder = try Encoder(
                picture,
                send: { kind, data in
                    lock.withLock { received.append((kind, data)) }
                    arrived.signal()
                }, failed: { check(false, "compression: \($0)") })
            // Nobody reads: the encoder stops by itself.
            for step in 0..<30 {
                let image = draw(picture, step)
                encoder.queue.sync { encoder.submit(image) }
                Thread.sleep(forTimeInterval: 0.016)
            }
            Thread.sleep(forTimeInterval: 0.3)
            let waiting = lock.withLock { received.count }
            check((2...6).contains(waiting), "\(waiting) images nobody has read")
            for _ in 0..<waiting { arrived.wait() }
            for step in 30..<60 {
                encoder.acknowledge()
                let image = draw(picture, step)
                encoder.queue.sync { encoder.submit(image) }
                check(arrived.wait(timeout: .now() + 2) == .success, "image \(step)")
            }
            encoder.close()
            encoder.queue.sync {}
            let all = lock.withLock { received }
            check(all[0].0 == .key && all[0].1.starts(with: [0, 0, 0, 1, 39]), "the first one stands alone")
            check(all.allSatisfy { $0.1.starts(with: [0, 0, 0, 1]) }, "the form Windows reads")
            check(all.dropFirst().contains { $0.0 == .delta }, "the others follow")
            if let file, !sharp { try images(all, picture, file) }
        }
    }

    private static func images(_ all: [(Kind, Data)], _ picture: Picture, _ file: String) throws {
        let packets = try packet(.picture, JSONEncoder().encode(picture)) + all.map { packet($0, $1) }.joined()
        try Data(packets).write(to: URL(fileURLWithPath: file))
    }

    static func draw(_ picture: Picture, _ step: Int) -> CVPixelBuffer {
        var buffer: CVPixelBuffer?
        let about = [kCVPixelBufferIOSurfacePropertiesKey: [:]] as CFDictionary
        CVPixelBufferCreate(
            nil, picture.width, picture.height, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, about, &buffer)
        let image = buffer!
        CVPixelBufferLockBaseAddress(image, [])
        defer { CVPixelBufferUnlockBaseAddress(image, []) }
        let light = CVPixelBufferGetBaseAddressOfPlane(image, 0)!
        let color = CVPixelBufferGetBaseAddressOfPlane(image, 1)!
        let wide = CVPixelBufferGetBytesPerRowOfPlane(image, 0)
        // A light bar that goes from left to right on a dark blue ground.
        memset(light, 60, wide * picture.height)
        for row in 0..<picture.height { memset(light + row * wide + step * 32, 220, 200) }
        let row = CVPixelBufferGetBytesPerRowOfPlane(image, 1)
        for place in stride(from: 0, to: row * picture.height / 2, by: 2) {
            color.storeBytes(of: 170, toByteOffset: place, as: UInt8.self)
            color.storeBytes(of: 110, toByteOffset: place + 1, as: UInt8.self)
        }
        return image
    }
}
