import Foundation

/// Why there is no screen, as the PC reads it.
enum Fault: String, Error {
    case recording, accessibility, key, locked, display, busy, stopped, failed
    /// The PC has gone: nobody to tell.
    case closed
}

/// The packets, each made of a kind, a length and what it contains.
enum Kind: UInt8 {
    case hello = 67, picture = 73, pulse = 72, key = 75, delta = 86, problem = 69
}

func write(_ data: Data, to file: Int32) throws {
    try data.withUnsafeBytes { bytes in
        var sent = 0
        while sent < bytes.count {
            let count = Darwin.write(file, bytes.baseAddress! + sent, bytes.count - sent)
            if count < 0 && errno == EINTR { continue }
            guard count > 0 else { throw Fault.closed }
            sent += count
        }
    }
}

func packet(_ kind: Kind, _ body: Data = Data()) -> Data {
    var length = UInt32(body.count).bigEndian
    return Data([kind.rawValue]) + Data(bytes: &length, count: 4) + body
}

/// The connection to the PC, seen from the app.
final class Wire: @unchecked Sendable {
    private let file: Int32
    private let writing = NSLock()

    init(_ file: Int32) {
        self.file = file
        var patience = timeval(tv_sec: 8, tv_usec: 0)
        let size = socklen_t(MemoryLayout<timeval>.size)
        setsockopt(file, SOL_SOCKET, SO_RCVTIMEO, &patience, size)
        setsockopt(file, SOL_SOCKET, SO_SNDTIMEO, &patience, size)
    }

    deinit { close(file) }

    func finish() { shutdown(file, SHUT_RDWR) }

    func send(_ kind: Kind, _ body: Data = Data()) throws {
        let bytes = packet(kind, body)
        try writing.withLock { try write(bytes, to: file) }
    }

    func read(_ count: Int) throws -> Data {
        var data = Data()
        var byte = [UInt8](repeating: 0, count: count)
        while data.count < count {
            let read = Darwin.read(file, &byte, count - data.count)
            if read < 0 && errno == EINTR { continue }
            guard read > 0 else { throw Fault.closed }
            data.append(contentsOf: byte[0..<read])
        }
        return data
    }

    /// Hands over the lines of the PC until it goes away.
    func lines(_ handle: (Data) throws -> Void) throws {
        var bytes = [UInt8](repeating: 0, count: 8192)
        var line = Data()
        while true {
            let read = Darwin.read(file, &bytes, bytes.count)
            if read < 0 && errno == EINTR { continue }
            guard read > 0 else { throw Fault.closed }
            for byte in bytes[0..<read] {
                if byte == 10 {
                    try handle(line)
                    line.removeAll(keepingCapacity: true)
                } else {
                    guard line.count < 4096 else { throw Fault.failed }
                    line.append(byte)
                }
            }
        }
    }
}
