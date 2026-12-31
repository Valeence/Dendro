import Foundation

/// The encoder never puts images out of order, but some chips do not say so in the stream. Without
/// it, the PC keeps several images aside before showing the first one. This adds it to the sequence
/// parameters (H.264, 7.3.2.1.1 and E.1.1), only for the form our encoder makes.
enum OrderedH264 {
    private struct Unknown: Error {}

    private struct Reader {
        var bits: [UInt8] = []
        var position = 0

        init(_ nal: UnsafeBufferPointer<UInt8>) throws {
            guard (5...512).contains(nal.count), nal[0] & 0x9f == 7, nal[1] == 100 else {
                throw Unknown()
            }
            var zeros = 0
            for index in 1..<nal.count {
                let byte = nal[index]
                if zeros == 2 && byte == 3 {
                    guard index + 1 < nal.count, nal[index + 1] <= 3 else { throw Unknown() }
                    zeros = 0
                    continue
                }
                zeros = byte == 0 ? zeros + 1 : 0
                for shift in (0...7).reversed() { bits.append((byte >> shift) & 1) }
            }
        }

        mutating func skip(_ count: Int) throws {
            guard position + count <= bits.count else { throw Unknown() }
            position += count
        }

        mutating func read(_ count: Int = 1) throws -> Int {
            let start = position
            try skip(count)
            return bits[start..<position].reduce(0) { $0 * 2 + Int($1) }
        }

        /// A number of variable length.
        mutating func number() throws -> Int {
            var length = 0
            while try read() == 0 {
                length += 1
                guard length <= 16 else { throw Unknown() }
            }
            return try (1 << length) - 1 + read(length)
        }

        /// Where the restriction goes, how many images are kept, and whether there are details on
        /// the display already.
        mutating func layout() throws -> (Int, Int, Bool) {
            try skip(24)
            // Whole images, 8 bits, 4:2:0, without scaling lists.
            guard try number() <= 31, try number() == 1, try number() == 0, try number() == 0,
                try read(2) == 0, try number() <= 12
            else { throw Unknown() }
            switch try number() {
            case 0: _ = try number()
            case 2: break
            default: throw Unknown()
            }
            let kept = try number()
            guard (1...16).contains(kept) else { throw Unknown() }
            try skip(1)
            _ = try number()
            _ = try number()
            guard try read() == 1 else { throw Unknown() }
            try skip(1)
            if try read() == 1 { for _ in 0..<4 { _ = try number() } }
            let details = try read() == 1
            if details {
                if try read() == 1, try read(8) == 255 { try skip(32) }
                if try read() == 1 { try skip(1) }
                if try read() == 1 {
                    try skip(4)
                    if try read() == 1 { try skip(24) }
                }
                if try read() == 1 {
                    _ = try number()
                    _ = try number()
                }
                if try read() == 1 { try skip(65) }
                guard try read(2) == 0 else { throw Unknown() }
                try skip(1)
                // Said already: nothing to add.
                guard try read() == 0 else { throw Unknown() }
            }
            let cut = position - 1
            guard try read() == 1, bits.count - position < 8, !bits[position...].contains(1) else {
                throw Unknown()
            }
            return (cut, kept, details)
        }
    }

    /// Nil when there is nothing to change.
    static func restricted(_ nal: UnsafeBufferPointer<UInt8>) -> [UInt8]? {
        guard var reader = try? Reader(nal), let (cut, kept, details) = try? reader.layout() else {
            return nil
        }
        var bits = Array(reader.bits.prefix(cut))
        if !details { bits += [1, 0, 0, 0, 0, 0, 0, 0, 0] }
        bits += [1, 1]
        // The usual limits, no image out of order, and room for those the encoder keeps.
        for value in [2, 1, 16, 16, 0, kept] {
            let code = value + 1
            let order = Int.bitWidth - 1 - code.leadingZeroBitCount
            bits += [UInt8](repeating: 0, count: order)
            for shift in (0...order).reversed() { bits.append(UInt8((code >> shift) & 1)) }
        }
        bits.append(1)
        while bits.count % 8 != 0 { bits.append(0) }
        var result = [nal[0]]
        for start in stride(from: 0, to: bits.count, by: 8) {
            let byte = bits[start..<start + 8].reduce(UInt8(0)) { ($0 << 1) | $1 }
            if byte <= 3 && result.suffix(2).elementsEqual([0, 0]) { result.append(3) }
            result.append(byte)
        }
        return result
    }
}
