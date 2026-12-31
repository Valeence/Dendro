import Foundation

// macOS gives the right to see the screen to an app, not to an SSH session. SSH runs this program
// with `--relay`, which opens the app and passes the bytes on through a socket that only this user
// can reach. Nothing listens on the network, and nothing stays afterwards.

private func socketAt(_ path: String, _ act: (UnsafePointer<sockaddr>, socklen_t) -> Int32) -> Bool {
    var address = sockaddr_un()
    let bytes = Array(path.utf8) + [0]
    guard bytes.count <= MemoryLayout.size(ofValue: address.sun_path) else { return false }
    address.sun_family = sa_family_t(AF_UNIX)
    withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: bytes) }
    let size = socklen_t(MemoryLayout<sockaddr_un>.size)
    return withUnsafePointer(to: &address) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { act($0, size) == 0 }
    }
}

private func isOurs(_ file: Int32) -> Bool {
    var user: uid_t = 0
    var group: gid_t = 0
    return getpeereid(file, &user, &group) == 0 && user == getuid()
}

private func folder(_ token: String) throws -> String {
    guard UUID(uuidString: token)?.uuidString == token else { throw Fault.failed }
    return "/private/tmp/dendro-remote-\(token)"
}

private func forward(_ from: Int32, _ to: Int32) {
    var bytes = [UInt8](repeating: 0, count: 65536)
    while true {
        let read = Darwin.read(from, &bytes, bytes.count)
        if read < 0 && errno == EINTR { continue }
        guard read > 0, (try? write(Data(bytes[0..<read]), to: to)) != nil else { return }
    }
}

/// The side of the app.
func connect(_ token: String) throws -> Wire {
    let folder = try folder(token)
    var about = stat()
    guard lstat(folder, &about) == 0, about.st_uid == getuid(), about.st_mode & S_IFMT == S_IFDIR,
        about.st_mode & 0o077 == 0
    else { throw Fault.failed }
    let file = socket(AF_UNIX, SOCK_STREAM, 0)
    guard file >= 0 else { throw Fault.failed }
    let wire = Wire(file)
    guard socketAt(folder + "/io", { Darwin.connect(file, $0, $1) }), isOurs(file) else {
        throw Fault.failed
    }
    return wire
}

/// The side of SSH.
func relay(_ request: Request) throws {
    let token = UUID().uuidString
    let folder = try folder(token)
    guard mkdir(folder, 0o700) == 0 else { throw Fault.failed }
    let path = folder + "/io"
    defer {
        unlink(path)
        rmdir(folder)
    }
    let server = socket(AF_UNIX, SOCK_STREAM, 0)
    guard server >= 0 else { throw Fault.failed }
    defer { close(server) }
    guard socketAt(path, { bind(server, $0, $1) }), listen(server, 1) == 0 else {
        throw Fault.failed
    }
    // Only shown on the Mac.
    let from = ProcessInfo.processInfo.environment["SSH_CONNECTION"]?.split(separator: " ").first
    let open = Process()
    open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    open.arguments =
        ["-n", "-g", Bundle.main.bundleURL.path, "--args", "--session", token]
        + request.words + [String(from ?? "?")]
    open.standardInput = FileHandle.nullDevice
    open.standardOutput = FileHandle.nullDevice
    open.standardError = FileHandle.nullDevice
    try open.run()
    open.waitUntilExit()
    var waiting = pollfd(fd: server, events: Int16(POLLIN), revents: 0)
    // Nobody is signed in, so there is no screen to show.
    guard open.terminationStatus == 0, poll(&waiting, 1, 10_000) > 0 else { throw Fault.locked }
    let file = accept(server, nil, nil)
    guard file >= 0, isOurs(file) else { throw Fault.failed }
    DispatchQueue.global(qos: .userInteractive).async {
        forward(STDIN_FILENO, file)
        shutdown(file, SHUT_RDWR)
    }
    forward(file, STDOUT_FILENO)
}
