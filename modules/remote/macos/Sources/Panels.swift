import AppKit
import ApplicationServices

private let french = Locale.preferredLanguages.first?.hasPrefix("fr") == true
private func text(_ fr: String, _ en: String) -> String { french ? fr : en }

@MainActor private func label(
    _ value: String, _ frame: NSRect, _ size: CGFloat, _ weight: NSFont.Weight = .regular,
    _ color: NSColor = .labelColor
) -> NSTextField {
    let field = NSTextField(wrappingLabelWithString: value)
    field.frame = frame
    field.font = .systemFont(ofSize: size, weight: weight)
    field.textColor = color
    field.isSelectable = false
    return field
}

/// What stays on the Mac as long as its screen is shared, with the way to stop.
@MainActor final class Indicator: NSObject {
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    private let panel: NSPanel
    private let stop: () -> Void

    init(control: Bool, from: String, display: UInt32, stop: @escaping () -> Void) throws {
        self.stop = stop
        let number = NSDeviceDescriptionKey("NSScreenNumber")
        guard
            let box = NSScreen.screens.first(where: {
                $0.deviceDescription[number] as? UInt32 == display
            })?.visibleFrame
        else { throw Fault.display }
        let frame = NSRect(x: box.maxX - 312, y: box.maxY - 68, width: 300, height: 56)
        panel = NSPanel(
            contentRect: frame, styleMask: [.nonactivatingPanel, .borderless], backing: .buffered,
            defer: false)
        super.init()
        let title = control ? text("Écran contrôlé", "Screen controlled") : text("Écran partagé", "Screen shared")
        let halt = text("Arrêter", "Stop")
        if let button = item.button {
            button.image = NSImage(systemSymbolName: "display", accessibilityDescription: title)
            button.contentTintColor = .systemRed
            button.toolTip = "Dendro · \(title) · \(halt)"
            button.target = self
            button.action = #selector(halted)
        }
        panel.isReleasedWhenClosed = false
        panel.hidesOnDeactivate = false
        panel.level = NSWindow.Level(rawValue: NSWindow.Level.statusBar.rawValue + 1)
        panel.isMovableByWindowBackground = true
        panel.collectionBehavior = [
            .canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle,
        ]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        let back = NSView(frame: NSRect(origin: .zero, size: frame.size))
        back.wantsLayer = true
        back.layer?.cornerRadius = 14
        back.layer?.backgroundColor = NSColor(white: 0.1, alpha: 0.98).cgColor
        back.addSubview(label("●", NSRect(x: 14, y: 19, width: 18, height: 18), 12, .bold, .systemRed))
        back.addSubview(label(title, NSRect(x: 36, y: 28, width: 160, height: 18), 13, .semibold, .white))
        let place = NSRect(x: 36, y: 10, width: 160, height: 16)
        let origin = label("Dendro · \(from)", place, 11, .regular, NSColor(white: 0.75, alpha: 1))
        origin.maximumNumberOfLines = 1
        origin.lineBreakMode = .byTruncatingTail
        back.addSubview(origin)
        let button = NSButton(title: halt, target: self, action: #selector(halted))
        button.bezelStyle = .rounded
        button.frame = NSRect(x: 200, y: 12, width: 88, height: 32)
        back.addSubview(button)
        panel.contentView = back
        panel.orderFrontRegardless()
        guard visible else {
            hide()
            throw Fault.failed
        }
    }

    var visible: Bool { panel.isVisible }

    @objc private func halted() { stop() }

    func hide() {
        NSStatusBar.system.removeStatusItem(item)
        panel.orderOut(nil)
    }
}

/// The window of the app when it is opened by hand: the two rights that macOS asks for.
@MainActor final class Rights: NSObject, NSWindowDelegate {
    private let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 480, height: 270), styleMask: [.titled, .closable],
        backing: .buffered, defer: false)
    private let recording = NSButton()
    private let control = NSButton()
    private let note = label("", NSRect(x: 28, y: 24, width: 424, height: 50), 12, .regular, .secondaryLabelColor)

    func show() {
        window.title = "Dendro Remote"
        window.isReleasedWhenClosed = false
        window.delegate = self
        let view = window.contentView!
        let title = text("Voir ce Mac depuis ton PC", "See this Mac from your PC")
        view.addSubview(label(title, NSRect(x: 28, y: 216, width: 424, height: 28), 20, .bold))
        func row(_ y: CGFloat, _ name: String, _ why: String, _ button: NSButton, _ action: Selector) {
            view.addSubview(label(name, NSRect(x: 28, y: y + 18, width: 270, height: 20), 13, .semibold))
            view.addSubview(label(why, NSRect(x: 28, y: y, width: 270, height: 18), 12, .regular, .secondaryLabelColor))
            button.frame = NSRect(x: 312, y: y + 2, width: 144, height: 32)
            button.bezelStyle = .rounded
            button.target = self
            button.action = action
            view.addSubview(button)
        }
        row(
            152, text("Enregistrement de l’écran", "Screen recording"),
            text("Pour voir l’écran.", "To see the screen."), recording, #selector(askRecording))
        row(
            96, text("Accessibilité", "Accessibility"),
            text("Pour la souris et le clavier.", "For the mouse and the keyboard."), control,
            #selector(askControl))
        view.addSubview(note)
        check()
        Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.check() }
        }
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    private func check() {
        for (button, given) in [(recording, Access.recording), (control, Access.control)] {
            button.title = given ? text("Autorisé", "Allowed") : text("Autoriser…", "Allow…")
            button.isEnabled = !given
        }
        note.stringValue =
            Access.recording && Access.control
            ? text(
                "Tout est prêt. Tu peux fermer cette fenêtre et ouvrir l’écran depuis le PC.",
                "Everything is ready. You can close this window and open the screen from the PC.")
            : text(
                "Active « Dendro Remote » dans Réglages Système. Si macOS propose de quitter l’app, accepte.",
                "Turn on “Dendro Remote” in System Settings. If macOS offers to quit the app, accept.")
    }

    private func settings(_ page: String) {
        let address = "x-apple.systempreferences:com.apple.preference.security?Privacy_\(page)"
        NSWorkspace.shared.open(URL(string: address)!)
    }

    @objc private func askRecording() {
        if !CGRequestScreenCaptureAccess() { settings("ScreenCapture") }
    }

    @objc private func askControl() {
        let prompt = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        if !AXIsProcessTrustedWithOptions([prompt: true] as CFDictionary) { settings("Accessibility") }
    }

    func windowWillClose(_ notification: Notification) { NSApp.terminate(nil) }
}
