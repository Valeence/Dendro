import CoreGraphics
import Foundation

/// What the user does on the PC. The places go from 0 to 1 on the image.
struct Input: Decodable {
    let k: String
    var x, y: Double?
    var b, n: Int?
    var dx, dy: Int32?
    var code: UInt16?
    var pressed, again: Bool?
    var text: String?

    func place(in bounds: CGRect) throws -> CGPoint {
        guard let x, let y, (0...1).contains(x), (0...1).contains(y) else { throw Fault.failed }
        return CGPoint(
            x: bounds.minX + x * (bounds.width - 1), y: bounds.minY + y * (bounds.height - 1))
    }
}

/// Repeats on the Mac what the user does, and lets go of everything it holds when it ends.
final class Hands {
    private let bounds: CGRect
    private let post: (CGEvent) -> Void
    private let source = CGEventSource(stateID: .privateState)
    private var keys: [CGKeyCode] = []
    private var buttons: [Int] = []
    private var clicks = [1, 1, 1]
    private var place = CGPoint.zero

    private static let modifiers: [CGKeyCode: CGEventFlags] = [
        54: .maskCommand, 55: .maskCommand, 56: .maskShift, 60: .maskShift,
        58: .maskAlternate, 61: .maskAlternate, 59: .maskControl, 62: .maskControl,
    ]
    private var flags: CGEventFlags {
        CGEventFlags(keys.compactMap { Self.modifiers[$0] })
    }

    init(bounds: CGRect, post: @escaping (CGEvent) -> Void = { $0.post(tap: .cghidEventTap) }) {
        self.bounds = bounds
        self.post = post
        // The mouse and the keyboard of the Mac keep working.
        source?.localEventsSuppressionInterval = 0
    }

    func apply(_ input: Input) throws {
        switch input.k {
        case "release": release()
        case "key":
            guard let code = input.code, let pressed = input.pressed else { throw Fault.failed }
            try key(code, pressed, input.again ?? false)
        case "text":
            try type(input.text ?? "")
        case "move":
            let last = place
            place = try input.place(in: bounds)
            let step = CGPoint(x: place.x - last.x, y: place.y - last.y)
            if let button = buttons.last {
                let drags: [CGEventType] = [
                    .leftMouseDragged, .rightMouseDragged, .otherMouseDragged,
                ]
                try mouse(drags[button], button, step)
            } else {
                try mouse(.mouseMoved, 0, step)
            }
        case "down", "up":
            place = try input.place(in: bounds)
            try button(input.b ?? 0, input.k == "down", input.n ?? 1)
        case "scroll":
            place = try input.place(in: bounds)
            guard let dx = input.dx, let dy = input.dy, (-2000...2000).contains(dx),
                (-2000...2000).contains(dy),
                let event = CGEvent(
                    scrollWheelEvent2Source: source, units: .pixel, wheelCount: 2, wheel1: -dy,
                    wheel2: -dx, wheel3: 0)
            else { throw Fault.failed }
            event.location = place
            event.flags = flags
            post(event)
        default: throw Fault.failed
        }
    }

    func release() {
        for held in buttons.reversed() { try? button(held, false, 1) }
        for held in keys.reversed() { try? key(held, false, false) }
    }

    private func mouse(_ type: CGEventType, _ button: Int, _ step: CGPoint = .zero) throws {
        guard let name = CGMouseButton(rawValue: UInt32(button)),
            let event = CGEvent(
                mouseEventSource: source, mouseType: type, mouseCursorPosition: place,
                mouseButton: name)
        else { throw Fault.failed }
        event.flags = flags
        event.setIntegerValueField(.mouseEventClickState, value: Int64(clicks[button]))
        event.setDoubleValueField(.mouseEventDeltaX, value: step.x)
        event.setDoubleValueField(.mouseEventDeltaY, value: step.y)
        post(event)
    }

    private func button(_ button: Int, _ down: Bool, _ count: Int) throws {
        guard (0...2).contains(button), (1...3).contains(count) else { throw Fault.failed }
        guard buttons.contains(button) != down else { return }
        if down {
            buttons.append(button)
            clicks[button] = count
        } else {
            buttons.removeAll { $0 == button }
        }
        let types: [CGEventType] =
            down
            ? [.leftMouseDown, .rightMouseDown, .otherMouseDown]
            : [.leftMouseUp, .rightMouseUp, .otherMouseUp]
        try mouse(types[button], button)
    }

    private func key(_ code: CGKeyCode, _ down: Bool, _ again: Bool) throws {
        guard code < 127 else { throw Fault.failed }
        let modifier = Self.modifiers[code] != nil
        let held = keys.contains(code)
        if held == down && !(down && again && !modifier) { return }
        guard let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)
        else { throw Fault.failed }
        if down && !held { keys.append(code) }
        if !down { keys.removeAll { $0 == code } }
        event.flags = flags
        if modifier { event.type = .flagsChanged }
        if down && held { event.setIntegerValueField(.keyboardEventAutorepeat, value: 1) }
        post(event)
    }

    /// The letters themselves, so that the two keyboards can be different.
    private func type(_ text: String) throws {
        let units = Array(text.utf16)
        guard (1...64).contains(units.count),
            !text.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
        else { throw Fault.failed }
        for down in [true, false] {
            guard let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: down)
            else { throw Fault.failed }
            event.flags = []
            event.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
            post(event)
        }
    }
}
