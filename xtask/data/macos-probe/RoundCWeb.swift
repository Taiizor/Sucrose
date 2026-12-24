// RoundCWeb.swift: the throwaway WKWebView probe of Round C (plan 06-30, 06-CONTEXT D-41, D-56 and D-57).
//
// It answers, on the GitHub-hosted macOS images, whether WKWebView can play real web themes through the custom scheme
// "sucrose-wallpaper://sucrose.wallpaper.engine/" served by a WKURLSchemeHandler, which the WKWebView engine of Sucrose
// would be built on. It is not product code, it is not built by Cargo and it is not a flag of any Sucrose binary. Only
// .github/workflows/macos-probe.yml compiles it (swiftc) and runs it: one process per check, each under a time limit.
// No private API is used and no loopback server is started (D-41).
//
//     round-c-web fetch <out>                 downloads six public store themes into <out>/<number>/ (CI only)
//     round-c-web origin <folder>             the page of ours in <folder>, through the custom scheme
//     round-c-web asks <folder>               camera, microphone, location and notification requests of that page
//     round-c-web themes <folder>             each theme that fetch wrote into <folder>, read by both routes (the own
//                                             window's copy and screencapture) after a green WebGL canvas as control
//     round-c-web youtube scheme|simulated    the public fixture video from the custom scheme or from the https address
//     round-c-web stores                      website data stores with an identifier and without persistence
//
// Output: exactly one JSON object on stdout for a check (keys "check", "ok" and the facts it could read), and notes on
// stderr. Every fact is also written at once to the file named by ROUND_C_PARTIAL, so that a check that is killed or
// crashes leaves what it had. The pictures go into the working directory. A check never waits for input. "ok" says
// that the check ran to its end, not that the answer is yes.
//
// The themes are other people's work: they are kept in the folder given to "fetch" only, never printed and never
// uploaded. Only names, sizes, error texts and screenshots leave the runner.

import AppKit
import CoreAudio
import CoreGraphics
import Foundation
import WebKit

typealias JSON = [String: Any]

enum VirtualOrigin {
    static let scheme = "sucrose-wallpaper"
    static let host = "sucrose.wallpaper.engine"
    static let origin = "sucrose-wallpaper://sucrose.wallpaper.engine"
}

// MARK: - The report and the watchdog

func note(_ line: String) {
    // Unbuffered, so the notes survive a kill.
    FileHandle.standardError.write(Data((line + "\n").utf8))
}

func orNull(_ value: Any?) -> Any {
    if let value = value {
        return value
    }
    return NSNull()
}

// A value JSONSerialization can write: a number that is not finite becomes its name.
func clean(_ value: Any) -> Any {
    if let map = value as? [String: Any] {
        return map.mapValues { clean($0) }
    }
    if let list = value as? [Any] {
        return list.map { clean($0) }
    }
    if let number = value as? NSNumber, !number.doubleValue.isFinite {
        return "\(number)"
    }
    return value
}

func jsonLine(_ facts: JSON) -> Data {
    var line = Data("{\"check\":\"unserialisable\",\"ok\":false}".utf8)
    if JSONSerialization.isValidJSONObject(facts),
        let data = try? JSONSerialization.data(withJSONObject: facts, options: [.sortedKeys])
    {
        line = data
    }
    line.append(contentsOf: [10])
    return line
}

final class Report: @unchecked Sendable {
    private let lock = NSLock()
    private var facts: JSON
    private var printed = false
    private let partial: String?

    init(check: String, keepPartial: Bool = true) {
        facts = ["check": check, "program": "round-c-web"]
        partial = keepPartial ? ProcessInfo.processInfo.environment["ROUND_C_PARTIAL"] : nil
    }

    func set(_ key: String, _ value: Any) {
        lock.lock()
        defer { lock.unlock() }
        let cleaned = clean(value)
        facts[key] = cleaned
        note("\(key) = \(cleaned)")
        if let partial = partial {
            var copy = facts
            copy["ok"] = false
            copy["partial"] = true
            try? jsonLine(copy).write(to: URL(fileURLWithPath: partial), options: .atomic)
        }
    }

    // Prints the one JSON object of the check, once.
    func emit(ok: Bool) {
        lock.lock()
        defer { lock.unlock() }
        if printed {
            return
        }
        printed = true
        facts["ok"] = ok
        FileHandle.standardOutput.write(jsonLine(facts))
    }
}

func startWatchdog(_ report: Report, seconds: Double) {
    Thread.detachNewThread {
        Thread.sleep(forTimeInterval: seconds)
        note("watchdog: the check did not finish in \(seconds) s")
        report.set("watchdog", true)
        report.emit(ok: false)
        _exit(3)
    }
}

// What a completion handler hands back to the code that waits for it.
final class Box: @unchecked Sendable {
    var done = false
    var value: Any?
    var data: Data?
    var response: URLResponse?
    var failure: String?
}

func describe(_ error: Error) -> String {
    let underlying = error as NSError
    let message = (underlying.userInfo["WKJavaScriptExceptionMessage"] as? String) ?? underlying.localizedDescription
    return String("\(underlying.domain) \(underlying.code): \(message)".prefix(300))
}

// MARK: - Event loop, application, windows, pictures

// Serves AppKit events for the given time, so windows are drawn and completion handlers run.
@MainActor
func pump(_ seconds: TimeInterval) {
    let app = NSApplication.shared
    let deadline = Date(timeIntervalSinceNow: seconds)
    repeat {
        autoreleasepool {
            if let event = app.nextEvent(
                matching: .any, until: Date(timeIntervalSinceNow: 0.05), inMode: .default, dequeue: true)
            {
                app.sendEvent(event)
            }
        }
    } while Date() < deadline
}

@MainActor
@discardableResult
func pumpUntil(_ seconds: TimeInterval, _ condition: () -> Bool) -> Bool {
    let deadline = Date(timeIntervalSinceNow: seconds)
    while !condition() {
        if Date() >= deadline {
            return false
        }
        pump(0.1)
    }
    return true
}

@MainActor
func startApplication() {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    app.finishLaunching()
    pump(0.5)
}

// A window as the desktop surface is made (crates/sucrose-platform/src/os_macos/surface.rs).
@MainActor
func desktopWindow(_ frame: NSRect) -> NSWindow {
    let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopWindow)))
    window.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
    window.ignoresMouseEvents = true
    window.isOpaque = true
    window.hasShadow = false
    window.backgroundColor = NSColor.black
    window.setFrame(frame, display: true)
    return window
}

// What is on screen, front to back: the owner's pid, the layer and the bounds. No title of a window is read.
func onScreenWindows() -> [JSON] {
    let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [JSON]) ?? []
    return list.map { info -> JSON in
        var bounds = CGRect.zero
        if let dictionary = info[kCGWindowBounds as String] as? NSDictionary,
            let rect = CGRect(dictionaryRepresentation: dictionary as CFDictionary)
        {
            bounds = rect
        }
        let pid = (info[kCGWindowOwnerPID as String] as? Int) ?? 0
        return [
            "number": (info[kCGWindowNumber as String] as? Int) ?? 0,
            "pid": pid,
            "bundle": orNull(NSRunningApplication(processIdentifier: pid_t(pid))?.bundleIdentifier),
            "owner": orNull(info[kCGWindowOwnerName as String] as? String),
            "layer": (info[kCGWindowLayer as String] as? Int) ?? 0,
            "width": Double(bounds.width),
            "height": Double(bounds.height),
        ]
    }
}

// The window server's copy of one window of this process. CGWindowListCreateImage is not in the macOS 15 SDK any more,
// so it is looked up at run time (as crates/sucrose-platform/src/os_macos/hold.rs does).
func ownWindowImage(_ number: Int) -> CGImage? {
    typealias Create = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> UnsafeMutableRawPointer?
    // RTLD_DEFAULT is the pointer -2; Swift does not import the macro.
    guard let symbol = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage") else {
        return nil
    }
    let create = unsafeBitCast(symbol, to: Create.self)
    // kCGWindowListOptionIncludingWindow (8) with kCGWindowImageBoundsIgnoreFraming (1).
    guard let pointer = create(CGRect.null, 8, UInt32(number), 1) else {
        return nil
    }
    return Unmanaged<CGImage>.fromOpaque(pointer).takeRetainedValue()
}

// One screencapture of the main display under its own watchdog: a dialog nobody can click must not hang the check.
@MainActor
func screencapture() -> CGImage? {
    let path = NSTemporaryDirectory() + "round-c-web-\(getpid()).png"
    try? FileManager.default.removeItem(atPath: path)
    defer { try? FileManager.default.removeItem(atPath: path) }
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    process.arguments = ["-x", "-D", "1", path]
    do {
        try process.run()
    } catch {
        note("screencapture did not start: \(error)")
        return nil
    }
    let deadline = Date(timeIntervalSinceNow: 12)
    while process.isRunning && Date() < deadline {
        pump(0.1)
    }
    if process.isRunning {
        kill(process.processIdentifier, SIGKILL)
        process.waitUntilExit()
        note("screencapture: timeout")
        return nil
    }
    process.waitUntilExit()
    guard let data = FileManager.default.contents(atPath: path) else {
        note("screencapture: no picture, exit \(process.terminationStatus)")
        return nil
    }
    return NSBitmapImageRep(data: data)?.cgImage
}

func writePicture(_ image: CGImage?, to name: String) {
    guard let image = image,
        let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
    else {
        note("no picture for \(name)")
        return
    }
    try? data.write(to: URL(fileURLWithPath: name))
}

// The measure of a theme's picture (06-CONTEXT D-57 (6)): in the middle of the picture (60 % of the width and of the
// height, so the menu bar and the Dock are outside) the share of pixels that differ by more than 24 of 255 in a channel
// from the most frequent colour there. -1 when it cannot be read.
func contentShare(_ image: CGImage) -> Double {
    let middle = CGRect(
        x: image.width / 5, y: image.height / 5, width: image.width * 3 / 5, height: image.height * 3 / 5)
    guard let part = image.cropping(to: middle), let space = CGColorSpace(name: CGColorSpace.sRGB) else {
        return -1
    }
    let width = part.width
    let height = part.height
    var bytes = [UInt8](repeating: 0, count: width * height * 4)
    let drawn = bytes.withUnsafeMutableBytes { buffer -> Bool in
        guard
            let context = CGContext(
                data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        else {
            return false
        }
        context.draw(part, in: CGRect(x: 0, y: 0, width: width, height: height))
        return true
    }
    if !drawn || bytes.isEmpty {
        return -1
    }
    var counts: [UInt32: Int] = [:]
    for offset in stride(from: 0, to: bytes.count, by: 4) {
        let red = UInt32(bytes[offset])
        let green = UInt32(bytes[offset + 1])
        let blue = UInt32(bytes[offset + 2])
        counts[red << 16 | green << 8 | blue, default: 0] += 1
    }
    guard let common = counts.max(by: { $0.value < $1.value })?.key else {
        return -1
    }
    var differing = 0
    for (colour, count) in counts {
        let far = [16, 8, 0].contains { (shift: UInt32) -> Bool in
            let here = Int((colour >> shift) & 255)
            let there = Int((common >> shift) & 255)
            return abs(here - there) > 24
        }
        if far {
            differing += count
        }
    }
    return Double(differing) / Double(width * height)
}

// MARK: - The custom scheme

struct Reply: Sendable {
    let status: Int
    let headers: [String: String]
    let body: Data
}

// The MIME table of crates/sucrose-engine-web/src/mime.rs, the types a theme uses.
func mimeType(_ name: String) -> String {
    let table: [String: String] = [
        "html": "text/html", "htm": "text/html", "js": "application/javascript", "mjs": "application/javascript",
        "json": "application/json", "css": "text/css", "png": "image/png", "jpg": "image/jpeg", "jpeg": "image/jpeg",
        "gif": "image/gif", "webp": "image/webp", "svg": "image/svg+xml", "ico": "image/x-icon", "bmp": "image/bmp",
        "mp4": "video/mp4", "webm": "video/webm", "ogg": "audio/ogg", "mp3": "audio/mpeg", "wav": "audio/wav",
        "woff": "font/woff", "woff2": "font/woff2", "ttf": "font/ttf", "otf": "font/otf", "txt": "text/plain",
        "xml": "application/xml", "wasm": "application/wasm", "glb": "model/gltf-binary", "gltf": "model/gltf+json",
        "hdr": "image/vnd.radiance", "csv": "text/csv",
    ]
    return table[(name as NSString).pathExtension.lowercased()] ?? "application/octet-stream"
}

enum ByteRange {
    case full
    case partial(Int, Int)
    case unsatisfiable
}

// One range, as crates/sucrose-engine-web/src/origin.rs reads it.
func byteRange(_ header: String, length: Int) -> ByteRange {
    let trimmed = header.trimmingCharacters(in: .whitespaces)
    if !trimmed.hasPrefix("bytes=") {
        return .full
    }
    let spec = trimmed.dropFirst(6)
    guard let dash = spec.firstIndex(of: "-") else {
        return .full
    }
    let first = spec[..<dash].trimmingCharacters(in: .whitespaces)
    let last = spec[spec.index(after: dash)...].trimmingCharacters(in: .whitespaces)
    if first.isEmpty {
        guard let count = Int(last), count >= 0 else {
            return .full
        }
        return count == 0 || length == 0 ? .unsatisfiable : .partial(max(length - count, 0), length - 1)
    }
    guard let start = Int(first), start >= 0 else {
        return .full
    }
    var end = length - 1
    if !last.isEmpty {
        guard let wanted = Int(last), wanted >= start else {
            return .full
        }
        end = min(wanted, length - 1)
    }
    return start >= length ? .unsatisfiable : .partial(start, end)
}

// The answer to one request over the folder "root", with the statuses and headers of the reply planner of the virtual
// origin (crates/sucrose-engine-web/src/serve.rs): 200, 206 with Content-Range, 416, 404 and the CORS headers.
func planReply(url: URL, range: String?, root: URL) -> Reply {
    var headers = [
        "Access-Control-Allow-Origin": "*",
        "Access-Control-Allow-Headers": "Content-Type",
        "Access-Control-Allow-Methods": "GET, POST, PUT, DELETE, OPTIONS, PATCH",
    ]
    func refuse() -> Reply {
        let body = Data("File not found.".utf8)
        headers["Content-Type"] = "text/plain"
        headers["Content-Length"] = String(body.count)
        return Reply(status: 404, headers: headers, body: body)
    }
    let parts = url.path.split(separator: "/").map(String.init)
    if url.host != VirtualOrigin.host || parts.isEmpty
        || parts.contains(where: { $0 == "." || $0 == ".." || $0.contains("\\") })
    {
        return refuse()
    }
    let base = root.resolvingSymlinksInPath()
    let file = base.appendingPathComponent(parts.joined(separator: "/")).resolvingSymlinksInPath()
    var directory: ObjCBool = false
    if !file.path.hasPrefix(base.path + "/")
        || !FileManager.default.fileExists(atPath: file.path, isDirectory: &directory) || directory.boolValue
    {
        return refuse()
    }
    guard let data = try? Data(contentsOf: file) else {
        return refuse()
    }
    headers["Accept-Ranges"] = "bytes"
    headers["Content-Type"] = mimeType(file.lastPathComponent)
    var status = 200
    var body = data
    switch range.map({ byteRange($0, length: data.count) }) ?? .full {
    case .full:
        break
    case .partial(let start, let end):
        status = 206
        headers["Content-Range"] = "bytes \(start)-\(end)/\(data.count)"
        body = data.subdata(in: start..<(end + 1))
    case .unsatisfiable:
        status = 416
        headers["Content-Range"] = "bytes */\(data.count)"
        headers["Content-Type"] = "text/plain"
        body = Data()
    }
    headers["Content-Length"] = String(body.count)
    return Reply(status: status, headers: headers, body: body)
}

// WebKit calls start and stop on the main thread, and a task that was stopped must not be called again (else WebKit
// raises an exception that ends the process). The file is read on a background queue; the answer is given on the main
// thread to a task that is still waited for.
@MainActor
final class SchemeHandler: NSObject, WKURLSchemeHandler {
    private let root: URL
    private var waiting: [Int: WKURLSchemeTask] = [:]
    private var numbers: [ObjectIdentifier: Int] = [:]
    private var last = 0
    private(set) var requests = 0
    private(set) var stopped = 0
    private(set) var methods: [String: Int] = [:]
    // Requests by file name, the requests with a Range header and the files answered with 404 or 416.
    private(set) var files: [String: Int] = [:]
    private(set) var ranges: [String] = []
    private(set) var failed: [String] = []

    init(root: URL) {
        self.root = root
        super.init()
    }

    func webView(_ webView: WKWebView, start urlSchemeTask: any WKURLSchemeTask) {
        let request = urlSchemeTask.request
        let method = request.httpMethod ?? "GET"
        guard let url = request.url else {
            urlSchemeTask.didFailWithError(URLError(.badURL))
            return
        }
        let range = request.value(forHTTPHeaderField: "Range")
        requests += 1
        methods[method, default: 0] += 1
        files["\(method) \(url.lastPathComponent)", default: 0] += 1
        if let range = range, ranges.count < 40 {
            ranges.append("\(method) \(url.lastPathComponent) \(range)")
        }
        last += 1
        let number = last
        waiting[number] = urlSchemeTask
        numbers[ObjectIdentifier(urlSchemeTask as AnyObject)] = number
        let root = self.root
        DispatchQueue.global().async {
            let reply = planReply(url: url, range: range, root: root)
            DispatchQueue.main.async {
                MainActor.assumeIsolated { self.answer(number, url: url, method: method, reply: reply) }
            }
        }
    }

    func webView(_ webView: WKWebView, stop urlSchemeTask: any WKURLSchemeTask) {
        if let number = numbers.removeValue(forKey: ObjectIdentifier(urlSchemeTask as AnyObject)) {
            waiting[number] = nil
            stopped += 1
        }
    }

    private func answer(_ number: Int, url: URL, method: String, reply: Reply) {
        guard let task = waiting[number] else {
            return
        }
        defer {
            if let task = waiting.removeValue(forKey: number) {
                numbers[ObjectIdentifier(task as AnyObject)] = nil
            }
        }
        if reply.status >= 400 && failed.count < 40 {
            failed.append("\(reply.status) \(url.lastPathComponent)")
        }
        guard
            let response = HTTPURLResponse(
                url: url, statusCode: reply.status, httpVersion: "HTTP/1.1", headerFields: reply.headers)
        else {
            task.didFailWithError(URLError(.badServerResponse))
            return
        }
        task.didReceive(response)
        if method != "HEAD" && !reply.body.isEmpty {
            if waiting[number] == nil {
                return
            }
            task.didReceive(reply.body)
        }
        if waiting[number] == nil {
            return
        }
        task.didFinish()
    }

    func facts() -> JSON {
        return [
            "requests": requests, "stopped": stopped, "methods": methods, "files": files, "ranges": ranges,
            "failed": failed,
        ]
    }
}

// MARK: - A page in a desktop-level window

enum Scripts {
    // Runs in every frame before the page's own scripts and passes its errors to the program.
    static let errors = """
        (function () {
          function send(kind, make) {
            try { window.webkit.messageHandlers.probe.postMessage({kind: kind, text: String(make()).slice(0, 300)}); }
            catch (ignored) {}
          }
          window.addEventListener('error', function (e) {
            if (e.target && e.target !== window) {
              send('resource', function () {
                return (e.target.tagName || '') + ' ' + String(e.target.src || e.target.href || '').split('/').pop();
              });
            } else {
              send('error', function () {
                return e.message + ' at ' + String(e.filename || '').split('/').pop() + ':' + e.lineno;
              });
            }
          }, true);
          window.addEventListener('unhandledrejection', function (e) {
            send('rejection', function () { return e.reason && e.reason.message ? e.reason.message : e.reason; });
          });
          var original = console.error;
          console.error = function () {
            var values = arguments;
            send('console', function () { return Array.prototype.map.call(values, String).join(' '); });
            return original.apply(console, values);
          };
        })();
        """

    // The property and compatible calls the engine would send (crates/sucrose-engine-web/src/js.rs), built in the page
    // from the theme's own two files, so that the file order of the controls is kept.
    static let calls = #"""
        (function (properties, compatible, files, samples) {
          var order = ["LoopMode", "ThemeType", "SystemBios", "SystemDate", "SystemAudio", "SystemTheme", "ShuffleMode",
            "StretchMode", "VolumeLevel", "SystemMemory", "SystemBattery", "SystemGraphic", "SystemNetwork",
            "SystemStorage", "SystemProcessor", "SystemMotherboard"];
          function format(template, args) {
            return String(template).replace(/\{\{|\}\}|\{(\d+)[^{}]*\}/g, function (found, index) {
              if (found === '{{') { return '{'; }
              if (found === '}}') { return '}'; }
              return args[Number(index)] === undefined ? '' : args[Number(index)];
            });
          }
          var calls = [];
          var set = properties ? JSON.parse(properties) : null;
          if (set && set.PropertyListener) {
            Object.keys(set.PropertyList || {}).forEach(function (key) {
              var control = set.PropertyList[key];
              if (control && control.type === 'filedropdown') { control.files = files[key] || null; }
              calls.push(['property ' + key, format(set.PropertyListener, [key, JSON.stringify(control, null, 2)])]);
            });
          }
          var templates = compatible ? JSON.parse(compatible) : null;
          if (templates) {
            order.forEach(function (key) {
              if (templates[key]) { calls.push(['compatible ' + key, format(templates[key], [samples[key]])]); }
            });
          }
          return calls;
        })
        """#
}

@MainActor
final class Page: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
    let window: NSWindow
    let web: WKWebView
    let handler: SchemeHandler?
    private(set) var messages: [JSON] = []
    private(set) var errors: [String] = []
    private(set) var errorCount = 0
    private(set) var loadedAt: Date?
    private(set) var navigationFailures: [String] = []
    private(set) var contentProcessEnded = false
    var onMessage: ((JSON) -> Void)?

    init(handler: SchemeHandler?, store: WKWebsiteDataStore) {
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = store
        configuration.mediaTypesRequiringUserActionForPlayback = []
        if let handler = handler {
            configuration.setURLSchemeHandler(handler, forURLScheme: VirtualOrigin.scheme)
        }
        configuration.userContentController.addUserScript(
            WKUserScript(source: Scripts.errors, injectionTime: .atDocumentStart, forMainFrameOnly: false))
        let frame = NSScreen.screens.first?.frame ?? NSRect(x: 0, y: 0, width: 1280, height: 720)
        window = desktopWindow(frame)
        web = WKWebView(frame: NSRect(origin: .zero, size: frame.size), configuration: configuration)
        self.handler = handler
        super.init()
        web.configuration.userContentController.add(self, name: "probe")
        web.navigationDelegate = self
        let content = NSView(frame: NSRect(origin: .zero, size: frame.size))
        content.addSubview(web)
        window.contentView = content
        window.orderFrontRegardless()
        pump(0.3)
    }

    func open(_ address: String) {
        guard let url = URL(string: address) else {
            navigationFailures.append("not an address: \(address)")
            return
        }
        _ = web.load(URLRequest(url: url))
    }

    // Runs one script and waits for it.
    func evaluate(_ script: String, seconds: Double = 5) -> (value: Any?, failure: String?) {
        let box = Box()
        web.evaluateJavaScript(script) { result, error in
            box.value = result
            if let error = error {
                box.failure = describe(error)
            }
            box.done = true
        }
        if !pumpUntil(seconds, { box.done }) {
            return (nil, "no answer in \(seconds) s")
        }
        return (box.value, box.failure)
    }

    func close() {
        web.stopLoading()
        web.configuration.userContentController.removeScriptMessageHandler(forName: "probe")
        web.navigationDelegate = nil
        web.removeFromSuperview()
        window.orderOut(nil)
        window.close()
        pump(0.5)
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let body = message.body as? JSON else {
            return
        }
        if let kind = body["kind"] as? String {
            errorCount += 1
            if errors.count < 20 {
                errors.append("\(kind): \((body["text"] as? String) ?? "")")
            }
            return
        }
        messages.append(body)
        onMessage?(body)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        loadedAt = Date()
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        navigationFailures.append(describe(error))
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        navigationFailures.append(describe(error))
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        contentProcessEnded = true
    }

    func facts() -> JSON {
        return [
            "loaded": loadedAt != nil, "errors": errors, "error_count": errorCount,
            "navigation_failures": navigationFailures, "content_process_ended": contentProcessEnded,
        ]
    }
}

// MARK: - fetch

enum Store {
    static let base = "https://sucrose.soferity.com"
    static let host = "sucrose.soferity.com"
    // 06-CONTEXT D-57 (7): the reason each one was picked is in the plan of this probe (06-30).
    static let themes: [(category: String, key: String)] = [
        ("System", "AudiOrbits-1"),
        ("System", "Living Room-1"),
        ("Abstract", "Fluid Simulation-1"),
        ("Abstract", "Fluid Simulation-2"),
        ("Technology", "Neo Matrix-1"),
        ("Time", "Flip Clock-1"),
    ]
    static let maxFiles = 80
    static let maxFolders = 40
    static let maxBytes = 20 * 1024 * 1024
    static let listingCap = 4 * 1024 * 1024
}

struct Listed {
    let name: String
    let path: String
    let size: Int
    let kind: String
    let download: String
}

struct Refusal: Error {
    let reason: String
    // The server did not answer: worth another try.
    var transport = false
}

// How often a request was tried again.
enum Retries {
    static var count = 0
}

func hasControlCharacter(_ text: String) -> Bool {
    return text.unicodeScalars.contains(where: { $0.value < 32 || $0.value == 127 })
}

func isSafeName(_ name: String) -> Bool {
    if name.isEmpty || name.allSatisfy({ $0 == "." || $0 == " " }) {
        return false
    }
    if name.contains("/") || name.contains("\\") {
        return false
    }
    return !hasControlCharacter(name)
}

// Whether a download address stays below the store's own address.
func isStoreAddress(_ address: String) -> Bool {
    if !address.hasPrefix(Store.base + "/") || address.hasPrefix(Store.base + "//") {
        return false
    }
    if address.contains("\\") || hasControlCharacter(address) {
        return false
    }
    let segments: [Substring] = address.split(separator: "/")
    return !segments.contains("..")
}

// Why an entry of a listing is not taken, as crates/sucrose-store/src/install.rs refuses it; nil when it is.
func refusal(_ entry: Listed, prefix: String) -> String? {
    if entry.kind != "file" && entry.kind != "dir" {
        return nil
    }
    if !isSafeName(entry.name) {
        return "an entry has a name that is not allowed"
    }
    if !entry.path.hasPrefix(prefix) {
        return "an entry is outside the theme folder"
    }
    let parts = entry.path.dropFirst(prefix.count).split(separator: "/", omittingEmptySubsequences: false)
        .map(String.init)
    if !parts.allSatisfy({ isSafeName($0) }) || parts.last != entry.name {
        return "an entry has a path that is not allowed"
    }
    if entry.kind == "file" {
        if !isStoreAddress(entry.download) {
            return "an entry has a download address outside the store"
        }
        if entry.size < 0 || entry.size > Store.maxBytes {
            return "an entry is larger than the allowed size"
        }
    }
    return nil
}

// Before anything is asked of the server: a listing of its own with entries that have to be refused.
func checkRules() -> String {
    let prefix = "Store/src/Category/Key/"
    func file(_ name: String, path: String, download: String, size: Int) -> Listed {
        return Listed(name: name, path: path, size: size, kind: "file", download: download)
    }
    let address = Store.base + "/" + prefix
    let good = file("a.txt", path: prefix + "a.txt", download: address + "a.txt", size: 3)
    if refusal(good, prefix: prefix) != nil {
        return "a good entry was refused"
    }
    let bad: [(String, Listed)] = [
        ("dot-dot", file("..", path: prefix + "..", download: address + "a.txt", size: 3)),
        ("slash", file("a/b", path: prefix + "a/b", download: address + "a.txt", size: 3)),
        ("backslash", file("a\\b", path: prefix + "a\\b", download: address + "a.txt", size: 3)),
        ("other-host", file("a.txt", path: prefix + "a.txt", download: "https://example.com/a.txt", size: 3)),
        ("over-the-cap", file("a.txt", path: prefix + "a.txt", download: address + "a.txt", size: Store.maxBytes + 1)),
    ]
    for (name, entry) in bad where refusal(entry, prefix: prefix) == nil {
        return name
    }
    return "ok"
}

// No redirect leaves the store's host.
final class OneHost: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
    ) {
        let allowed = request.url?.scheme == "https" && request.url?.host == Store.host
        completionHandler(allowed ? request : nil)
    }
}

// A request that did not get through is tried twice more: a theme that did not arrive says nothing about the engine.
func download(_ address: String, session: URLSession, cap: Int) throws -> Data {
    var tries = 1
    while true {
        do {
            return try downloadOnce(address, session: session, cap: cap)
        } catch let failure as Refusal where failure.transport && tries < 3 {
            tries += 1
            Retries.count += 1
            note("a request failed (\(failure.reason)), try \(tries)")
        }
    }
}

func downloadOnce(_ address: String, session: URLSession, cap: Int) throws -> Data {
    guard let url = URL(string: address), url.scheme == "https", url.host == Store.host else {
        throw Refusal(reason: "an address outside the store")
    }
    let box = Box()
    let finished = DispatchSemaphore(value: 0)
    let task = session.dataTask(with: url) { data, response, error in
        box.data = data
        box.response = response
        if let error = error {
            box.failure = describe(error)
        }
        finished.signal()
    }
    task.resume()
    if finished.wait(timeout: .now() + 45) == .timedOut {
        task.cancel()
        throw Refusal(reason: "a request did not answer in 45 s", transport: true)
    }
    if let failure = box.failure {
        throw Refusal(reason: failure, transport: true)
    }
    let response = box.response as? HTTPURLResponse
    if response?.statusCode != 200 || response?.url?.host != Store.host {
        throw Refusal(reason: "a request was answered with \(response?.statusCode ?? 0)")
    }
    let data = box.data ?? Data()
    if data.count > cap {
        throw Refusal(reason: "an answer is larger than \(cap) bytes")
    }
    return data
}

func parseListing(_ data: Data) throws -> [Listed] {
    guard let raw = (try? JSONSerialization.jsonObject(with: data)) as? [JSON] else {
        throw Refusal(reason: "a listing is not a JSON array of objects")
    }
    return raw.map { entry -> Listed in
        return Listed(
            name: (entry["name"] as? String) ?? "",
            path: (entry["path"] as? String) ?? "",
            size: (entry["size"] as? Int) ?? 0,
            kind: (entry["type"] as? String) ?? "",
            download: (entry["download_url"] as? String) ?? "")
    }
}

// Lists a theme with every folder below it, checks every entry and downloads it into "folder". "facts" holds what was
// counted when it throws.
func fetchTheme(_ category: String, _ key: String, into folder: String, session: URLSession, facts: inout JSON) throws {
    let prefix = "Store/src/\(category)/\(key)/"
    var files: [(relative: String, entry: Listed)] = []
    var bytes = 0
    var folders = 0
    var seen: Set<String> = []
    var pending = [""]
    while let sub = pending.popLast() {
        let path = "/v8/Kernel/File/Store/src/\(category)/\(key)" + (sub.isEmpty ? "" : "/\(sub)")
        guard let encoded = path.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) else {
            throw Refusal(reason: "a folder name cannot be put into an address")
        }
        let listing = try parseListing(
            try download(Store.base + encoded, session: session, cap: Store.listingCap))
        for entry in listing {
            if let reason = refusal(entry, prefix: prefix) {
                throw Refusal(reason: reason)
            }
            if entry.kind == "file" {
                files.append((String(entry.path.dropFirst(prefix.count)), entry))
                bytes += entry.size
            } else if entry.kind == "dir" {
                let relative = String(entry.path.dropFirst(prefix.count))
                if seen.insert(relative.lowercased()).inserted {
                    folders += 1
                    pending.append(relative)
                }
            }
            facts["files"] = files.count
            facts["folders"] = folders
            facts["bytes"] = bytes
            if files.count > Store.maxFiles || folders > Store.maxFolders || bytes > Store.maxBytes {
                throw Refusal(reason: "the listing adds up to more than the caps")
            }
        }
    }
    if files.isEmpty {
        throw Refusal(reason: "the listing names no file")
    }
    var received = 0
    for file in files {
        // As the app does it: only spaces are encoded.
        let data = try download(
            file.entry.download.replacingOccurrences(of: " ", with: "%20"), session: session, cap: Store.maxBytes)
        received += data.count
        if received > Store.maxBytes {
            throw Refusal(reason: "the files add up to more than the cap")
        }
        let target = URL(fileURLWithPath: folder).appendingPathComponent(file.relative)
        try FileManager.default.createDirectory(
            at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: target)
    }
    facts["bytes"] = received
}

func readText(_ path: String) -> String? {
    guard var text = try? String(contentsOfFile: path, encoding: .utf8) else {
        return nil
    }
    if text.hasPrefix("\u{feff}") {
        text.removeFirst()
    }
    return text
}

func readObject(_ path: String) -> JSON? {
    guard let text = readText(path) else {
        return nil
    }
    return (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? JSON
}

func checkFetch(_ report: Report, out: String) {
    let rules = checkRules()
    report.set("rules", rules)
    if rules != "ok" {
        return
    }
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = 30
    configuration.httpAdditionalHeaders = ["User-Agent": "probe/1.0 (macOS)"]
    let session = URLSession(configuration: configuration, delegate: OneHost(), delegateQueue: nil)
    try? FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)
    var entries: [JSON] = []
    for (index, theme) in Store.themes.enumerated() {
        let number = index + 1
        let folder = "\(out)/\(number)"
        try? FileManager.default.removeItem(atPath: folder)
        var entry: JSON = [
            "number": number, "category": theme.category, "key": theme.key, "files": 0, "folders": 0, "bytes": 0,
        ]
        do {
            try fetchTheme(theme.category, theme.key, into: folder, session: session, facts: &entry)
            guard let info = readObject("\(folder)/SucroseInfo.json"), let source = info["Source"] as? String else {
                throw Refusal(reason: "SucroseInfo.json names no Source")
            }
            entry["source"] = source
            entry["result"] = "fetched"
        } catch {
            try? FileManager.default.removeItem(atPath: folder)
            entry["result"] = "fetch failed"
            entry["reason"] = (error as? Refusal)?.reason ?? describe(error)
        }
        entries.append(entry)
        report.set("themes", entries)
        if let data = try? JSONSerialization.data(withJSONObject: entries, options: [.sortedKeys]) {
            try? data.write(to: URL(fileURLWithPath: "\(out)/themes.json"), options: .atomic)
        }
    }
    report.set("retries", Retries.count)
    report.set("fetched", entries.filter { ($0["result"] as? String) == "fetched" }.count)
}

// MARK: - origin

func hasAudioOutput() -> Bool {
    var address = AudioObjectPropertyAddress(
        mSelector: kAudioHardwarePropertyDefaultOutputDevice, mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain)
    var device = AudioDeviceID(0)
    var size = UInt32(MemoryLayout<AudioDeviceID>.size)
    let status = AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &device)
    return status == noErr && device != 0
}

func numberIn(_ map: Any?, _ key: String) -> Double {
    return ((map as? JSON)?[key] as? NSNumber)?.doubleValue ?? -1
}

func textIn(_ map: Any?, _ key: String) -> String {
    return ((map as? JSON)?[key] as? String) ?? ""
}

@MainActor
func checkOrigin(_ report: Report, folder: String) {
    startApplication()
    let hasTone = FileManager.default.fileExists(atPath: folder + "/tone.mp4")
    report.set("tone_mp4", hasTone)
    let output = hasAudioOutput()
    report.set("audio_output_device", output)
    let store = WKWebsiteDataStore.default()
    report.set("persistent_store", store.isPersistent)
    let handler = SchemeHandler(root: URL(fileURLWithPath: folder, isDirectory: true))
    let page = Page(handler: handler, store: store)
    var seen: JSON = [:]
    var video: JSON = [:]
    page.onMessage = { message in
        guard let key = message["key"] as? String else {
            return
        }
        let value = orNull(message["value"])
        seen[key] = value
        report.set("page_\(key)", value)
        // What was asked for the video, before the audio element asks for the same file.
        if key == "video" {
            video = [
                "gets": handler.files["GET tone.mp4"] ?? 0,
                "ranges": handler.ranges.filter { $0.hasPrefix("GET tone.mp4 ") },
            ]
            report.set("video_requests", video)
        }
    }
    page.open(VirtualOrigin.origin + "/index.html")
    let done = pumpUntil(60, { seen["done"] != nil })
    report.set("page_finished", done)
    report.set("page", page.facts())
    report.set("handler", handler.facts())

    var words: JSON = [:]
    var failing: [String] = []
    if (seen["origin"] as? String) != VirtualOrigin.origin {
        failing.append("origin")
    }
    if numberIn(seen["fetch"], "status") != 200 || textIn(seen["fetch"], "name") != "origin-probe" {
        failing.append("fetch")
    }
    if (seen["import_static"] as? String) != "module" {
        failing.append("import")
    }
    if (seen["import_dynamic"] as? String) != "module" {
        failing.append("dynamic-import")
    }
    if numberIn(seen["worker"], "answer") != 42 {
        failing.append("worker")
    }
    words["origin"] = failing.isEmpty ? "ok" : failing.joined(separator: "+")
    let secure: String = (seen["secure"] as? Bool).map { $0 ? "yes" : "no" } ?? "unknown"
    words["secure"] = secure
    var graphics: [String] = []
    if (seen["wasm"] as? String) == "ok" {
        graphics.append("wasm")
    }
    for name in ["webgl2", "webgl1"] where textIn(seen[name], "result") == "ok" {
        graphics.append(name)
    }
    words["wasm_webgl"] = graphics.isEmpty ? "none" : graphics.joined(separator: "+")
    words["storage_before"] = orNull((seen["storage"] as? JSON)?["before"])
    if hasTone && seen["video"] != nil {
        if numberIn(seen["video"], "readyState") < 2 || numberIn(seen["video"], "currentTime") <= 0 {
            words["range"] = "no-play"
        } else {
            words["range"] = ((video["ranges"] as? [String]) ?? []).isEmpty ? "whole" : "ranged"
        }
    } else {
        words["range"] = "unknown"
    }
    if !output || !hasTone {
        words["sound"] = "unknown"
    } else {
        let element = numberIn(seen["audio"], "currentTime") > 0.5
        let context =
            textIn(seen["audiocontext"], "state") == "running"
            && ((seen["audiocontext"] as? JSON)?["moved"] as? Bool) == true
        words["sound"] = element && context ? "yes" : "no"
    }
    report.set("words", words)
    pump(1)
    let picture = FileManager.default.fileExists(atPath: "origin.png") ? "origin-2.png" : "origin.png"
    writePicture(screencapture(), to: picture)
    // The stored value reaches the disk some time after it was set.
    pump(5)
    page.close()
}

// MARK: - asks

@MainActor
func checkAsks(_ report: Report, folder: String) {
    startApplication()
    let handler = SchemeHandler(root: URL(fileURLWithPath: folder, isDirectory: true))
    let page = Page(handler: handler, store: WKWebsiteDataStore.nonPersistent())
    let known = Set(onScreenWindows().compactMap { $0["number"] as? Int })
    var appeared: [Int: JSON] = [:]
    var finished = false
    page.onMessage = { message in
        guard let key = message["key"] as? String else {
            return
        }
        report.set("page_\(key)", orNull(message["value"]))
        if key == "done" {
            finished = true
        }
    }
    page.open(VirtualOrigin.origin + "/index.html?asks")
    pumpUntil(18, {
        for window in onScreenWindows() {
            let number = (window["number"] as? Int) ?? 0
            if !known.contains(number) && (window["pid"] as? Int) != Int(getpid()) && appeared[number] == nil {
                appeared[number] = window
                report.set("new_windows", Array(appeared.values))
            }
        }
        return finished
    })
    report.set("new_windows", Array(appeared.values))
    report.set("page_finished", finished)
    report.set("page", page.facts())
    writePicture(screencapture(), to: "asks.png")
    page.close()
}

// MARK: - themes

func literal(_ value: Any) -> String {
    guard let data = try? JSONSerialization.data(withJSONObject: value, options: [.fragmentsAllowed, .sortedKeys]),
        let text = String(data: data, encoding: .utf8)
    else {
        return "null"
    }
    return text
}

// A fixed sample payload for every compatible key; nothing of it is read from the machine.
func samplePayloads() -> [String: String] {
    let bands = (0..<128).map { Double($0 % 16) / 16 }
    let named: JSON = ["State": true, "Name": "probe"]
    let data: [String: JSON] = [
        "SystemAudio": [
            "State": true, "Title": "probe", "Artist": "probe", "AlbumTitle": "probe", "PlaybackState": "Playing",
            "Position": 1000, "EndTime": 60000, "ThumbnailString": "", "Data": bands, "DataLeft": bands,
            "DataRight": bands,
        ],
        "SystemDate": [
            "State": true, "Year": 2026, "Month": 1, "Day": 1, "Hour": 12, "Minute": 30, "Second": 15,
            "Millisecond": 0, "DayOfYear": 1, "DayOfWeek": 4, "Kind": 2,
        ],
        "SystemMemory": [
            "State": true, "Name": "Total Memory", "MemoryLoad": 50, "MemoryUsed": 8, "MemoryAvailable": 8,
        ],
        "SystemProcessor": ["State": true, "Name": "probe", "Now": 25, "Min": 1, "Max": 90, "Core": 4, "Thread": 8],
        "SystemGraphic": ["State": true, "Name": "probe", "Now": 10, "Min": 0, "Max": 50],
        "SystemNetwork": [
            "State": true, "Name": "probe", "Upload": 1000, "Download": 2000, "Total": 3000, "Ping": 10,
            "Online": true,
        ],
        "SystemBattery": named, "SystemBios": named, "SystemStorage": named, "SystemMotherboard": named,
    ]
    var samples = [
        "LoopMode": "True", "ThemeType": "Dark", "SystemTheme": "Dark", "ShuffleMode": "False",
        "StretchMode": "UniformToFill", "VolumeLevel": "100",
    ]
    for (key, value) in data {
        samples[key] = literal(value)
    }
    return samples
}

// The files of each filedropdown control, as the engine lists them.
func dropdownFiles(_ folder: String) -> [String: [String]] {
    var found: [String: [String]] = [:]
    let list = (readObject(folder + "/SucroseProperties.json")?["PropertyList"] as? JSON) ?? [:]
    for (key, value) in list {
        guard let control = value as? JSON, (control["type"] as? String) == "filedropdown",
            let sub = control["folder"] as? String, let filter = control["filter"] as? String,
            !sub.split(separator: "/").contains("..")
        else {
            continue
        }
        let names = (try? FileManager.default.contentsOfDirectory(atPath: folder + "/" + sub)) ?? []
        let extensions = filter.split(separator: "|").map { $0.replacingOccurrences(of: "*", with: "").lowercased() }
        found[key] = names.filter { name in
            extensions.contains { $0.isEmpty || $0 == "." || name.lowercased().hasSuffix($0) }
        }.sorted { $0.uppercased() < $1.uppercased() }
    }
    return found
}

@MainActor
func sendCalls(_ page: Page, folder: String) -> JSON {
    let arguments: [String] = [
        literal(orNull(readText(folder + "/SucroseProperties.json"))),
        literal(orNull(readText(folder + "/SucroseCompatible.json"))),
        literal(dropdownFiles(folder)),
        literal(samplePayloads()),
    ]
    let script: String = Scripts.calls + "(" + arguments.joined(separator: ", ") + ")"
    let built = page.evaluate(script)
    guard let calls = built.value as? [[String]] else {
        return ["built": 0, "failure": orNull(built.failure)]
    }
    var failures: [String] = []
    var sent = 0
    // One limit for all calls: many slow ones of one theme must not take the time of the themes after it.
    let deadline = Date(timeIntervalSinceNow: 15)
    for call in calls where call.count == 2 {
        if Date() >= deadline {
            break
        }
        sent += 1
        // "void 0" keeps a returned promise or node from being taken for a failure.
        let ran = page.evaluate(call[1] + "\n;void 0", seconds: 3)
        if let failure = ran.failure, failures.count < 10 {
            failures.append("\(call[0]): \(failure)")
        }
    }
    var result: JSON = ["built": calls.count, "failures": failures]
    if sent < calls.filter({ $0.count == 2 }).count {
        result["stopped"] = "stopped after 15 s"
        result["sent"] = sent
    }
    return result
}

// What both routes showed of a page: the window server's copy of the own window and screencapture.
struct Measured {
    var ownShares: [Double] = []
    var screenShares: [Double] = []
    var ownBest: CGImage?
    var screenBest: CGImage?
}

// A stroke of pointer events made by the page's own script: some themes draw only where the pointer moves. No input
// reaches the machine.
@MainActor
func strokePointer(_ page: Page) -> Bool {
    let script = """
        (function () {
          var canvas = document.querySelector('canvas');
          if (!canvas) { return false; }
          var step = 0;
          var timer = setInterval(function () {
            canvas.dispatchEvent(new MouseEvent('mousemove', {bubbles: true, view: window,
              clientX: window.innerWidth * (0.3 + 0.04 * step), clientY: window.innerHeight * (0.35 + 0.03 * step)}));
            step += 1;
            if (step >= 10) { clearInterval(timer); }
          }, 40);
          return true;
        })()
        """
    return (page.evaluate(script).value as? Bool) == true
}

// Pictures 3, 10 and 20 s after "start" by both routes; each route's shares and its picture with the highest one.
@MainActor
func measurePicture(_ page: Page, from start: Date, stroke: Bool) -> Measured {
    var measured = Measured()
    var ownHighest = -2.0
    var screenHighest = -2.0
    for after in [3.0, 10.0, 20.0] {
        if stroke {
            pump(max(start.addingTimeInterval(after - 1).timeIntervalSinceNow, 0.05))
            _ = strokePointer(page)
        }
        pump(max(start.addingTimeInterval(after).timeIntervalSinceNow, 0.05))
        let own = ownWindowImage(page.window.windowNumber)
        let ownShare = own.map { contentShare($0) } ?? -1
        measured.ownShares.append((ownShare * 10000).rounded() / 10000)
        if let image = own, ownShare > ownHighest {
            ownHighest = ownShare
            measured.ownBest = image
        }
        let screen = screencapture()
        let screenShare = screen.map { contentShare($0) } ?? -1
        measured.screenShares.append((screenShare * 10000).rounded() / 10000)
        if let image = screen, screenShare > screenHighest {
            screenHighest = screenShare
            measured.screenBest = image
        }
    }
    return measured
}

// The sRGB value (0...1) of the pixel in the middle of a picture.
func middlePixel(_ image: CGImage) -> [Double]? {
    let spot = CGRect(x: image.width / 2, y: image.height / 2, width: 1, height: 1)
    guard let single = image.cropping(to: spot), let space = CGColorSpace(name: CGColorSpace.sRGB) else {
        return nil
    }
    var bytes: [UInt8] = [0, 0, 0, 0]
    let drawn = bytes.withUnsafeMutableBytes { buffer -> Bool in
        guard
            let context = CGContext(
                data: buffer.baseAddress, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        else {
            return false
        }
        context.draw(single, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        return true
    }
    if !drawn {
        return nil
    }
    return [Double(bytes[0]) / 255, Double(bytes[1]) / 255, Double(bytes[2]) / 255]
}

// "held" when the middle of the picture is green, "black" when a picture came without it, "none" when none came.
func greenWord(_ image: CGImage?) -> String {
    guard let image = image, let read = middlePixel(image) else {
        return "none"
    }
    return read[0] < 0.25 && read[1] > 0.75 && read[2] < 0.25 ? "held" : "black"
}

// A canvas that WebGL clears to green in every frame, read by both routes: whether this image shows WebGL at all.
@MainActor
func webglControl(work: String) -> JSON {
    let html = """
        <!doctype html><html><body style="margin:0;background:#000">
        <canvas id="c" style="display:block;width:100vw;height:100vh"></canvas>
        <script>
        var canvas = document.getElementById('c');
        canvas.width = window.innerWidth;
        canvas.height = window.innerHeight;
        var kind = 'webgl2', gl = canvas.getContext('webgl2');
        if (!gl) { kind = 'webgl1'; gl = canvas.getContext('webgl'); }
        if (!gl) { kind = 'none'; }
        function frame() {
          if (gl) { gl.clearColor(0, 1, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT); }
          requestAnimationFrame(frame);
        }
        requestAnimationFrame(frame);
        </script></body></html>
        """
    try? html.write(toFile: work + "/webgl.html", atomically: true, encoding: .utf8)
    let page = Page(
        handler: SchemeHandler(root: URL(fileURLWithPath: work, isDirectory: true)),
        store: WKWebsiteDataStore.nonPersistent())
    page.open(VirtualOrigin.origin + "/webgl.html")
    pumpUntil(10, { page.loadedAt != nil })
    pump(3)
    let own = ownWindowImage(page.window.windowNumber)
    let screen = screencapture()
    writePicture(own, to: "theme-webgl-own.png")
    writePicture(screen, to: "theme-webgl-screen.png")
    let context = page.evaluate("kind").value as? String
    page.close()
    return ["context": orNull(context), "own": greenWord(own), "screen": greenWord(screen)]
}

// The address of a theme's Source file in the virtual origin, or nil when it is a web address.
func themeAddress(_ source: String) -> String? {
    if source.contains("://") {
        return nil
    }
    let path = source.replacingOccurrences(of: "\\", with: "/")
    guard let encoded = path.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) else {
        return nil
    }
    return VirtualOrigin.origin + (encoded.hasPrefix("/") ? "" : "/") + encoded
}

@MainActor
func checkThemes(_ report: Report, folder: String) {
    startApplication()
    guard let data = FileManager.default.contents(atPath: folder + "/themes.json"),
        let fetched = (try? JSONSerialization.jsonObject(with: data)) as? [JSON]
    else {
        report.set("error", "no themes.json: fetch did not run")
        return
    }

    // An empty black page first: at 1 % or more something else covers the middle of the screen.
    let work = NSTemporaryDirectory() + "round-c-control-\(getpid())"
    try? FileManager.default.createDirectory(atPath: work, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(atPath: work) }
    try? "<!doctype html><body style=\"margin:0;background:#000\"></body>".write(
        toFile: work + "/black.html", atomically: true, encoding: .utf8)
    let black = Page(
        handler: SchemeHandler(root: URL(fileURLWithPath: work, isDirectory: true)),
        store: WKWebsiteDataStore.nonPersistent())
    black.open(VirtualOrigin.origin + "/black.html")
    pumpUntil(10, { black.loadedAt != nil })
    let control = measurePicture(black, from: black.loadedAt ?? Date(), stroke: false)
    // A screen that is covered, or gives no picture, does not count for the themes.
    let covered = control.screenBest == nil || (control.screenShares.max() ?? -1) >= 0.01
    writePicture(control.screenBest, to: "theme-control.png")
    report.set(
        "control",
        [
            "screen_shares": control.screenShares, "own_shares": control.ownShares,
            "something_covers_the_middle": orNull(control.screenBest == nil ? nil : covered),
            "themes_measured_from": covered ? "the window server's copy of the own window" : "both routes",
        ] as JSON)
    black.close()
    report.set("webgl_control", webglControl(work: work))

    var entries: [JSON] = []
    for theme in fetched {
        let number = (theme["number"] as? Int) ?? 0
        var entry: JSON = ["number": number, "key": orNull(theme["key"] as? String)]
        if (theme["result"] as? String) != "fetched" {
            entry["result"] = "not fetched"
            entries.append(entry)
            report.set("themes", entries)
            continue
        }
        let root = "\(folder)/\(number)"
        entry["result"] = "opened"
        entries.append(entry)
        report.set("themes", entries)
        let source = (theme["source"] as? String) ?? ""
        entry["source"] = source
        guard let address = themeAddress(source) else {
            entry["result"] = "the Source is a web address"
            entries[entries.count - 1] = entry
            report.set("themes", entries)
            continue
        }
        let handler = SchemeHandler(root: URL(fileURLWithPath: root, isDirectory: true))
        let page = Page(handler: handler, store: WKWebsiteDataStore.nonPersistent())
        page.open(address)
        pumpUntil(20, { page.loadedAt != nil || page.contentProcessEnded })
        let start = page.loadedAt ?? Date()
        entry["calls"] = sendCalls(page, folder: root)
        entry["has_canvas"] = strokePointer(page)
        let picture = measurePicture(page, from: start, stroke: true)
        writePicture(picture.ownBest, to: "theme-\(number)-own.png")
        writePicture(picture.screenBest, to: "theme-\(number)-screen.png")
        entry["shares_own"] = picture.ownShares
        entry["shares_screen"] = picture.screenShares
        // The better route decides, and its picture is theme-<number>.png.
        let ownMost = picture.ownBest == nil ? -1 : (picture.ownShares.max() ?? -1)
        let screenMost = picture.screenBest == nil || covered ? -1 : (picture.screenShares.max() ?? -1)
        let fromScreen = screenMost > ownMost
        writePicture(fromScreen ? picture.screenBest : picture.ownBest, to: "theme-\(number).png")
        entry["route"] = fromScreen ? "screencapture" : "own window"
        // No picture at all says nothing about the theme.
        if max(ownMost, screenMost) >= 0 {
            entry["shown"] = max(ownMost, screenMost) >= 0.01
        }
        let state = page.evaluate("document.readyState")
        entry["ready_state"] = orNull(state.value as? String ?? state.failure)
        for (key, value) in page.facts() {
            entry[key] = value
        }
        entry["requests"] = handler.requests
        entry["failed_requests"] = handler.failed.count
        entry["failed"] = handler.failed
        entries[entries.count - 1] = entry
        report.set("themes", entries)
        page.close()
    }
    report.set("shown", entries.filter { ($0["shown"] as? Bool) == true }.count)
}

// MARK: - youtube

enum Player {
    // The public video of apps/sucrose/tests/fixtures/web-themes/youtube/SucroseInfo.json.
    static let videoID = "znNllvBt_Jg"

    static let page = """
        <!doctype html>
        <html><head><meta charset="utf-8"><meta name="referrer" content="strict-origin-when-cross-origin">
        <style>body{margin:0;background:#000}#player{width:100%;height:100vh}</style></head>
        <body><div id="player"></div>
        <script>
        function send(event, data) { window.webkit.messageHandlers.probe.postMessage({event: event, data: data}); }
        function onYouTubeIframeAPIReady() {
          var vars = {autoplay: 1, mute: 1, playsinline: 1};
          if (location.origin && location.origin !== 'null') { vars.origin = location.origin; }
          new YT.Player('player', {width: '100%', height: '100%', videoId: 'VIDEO', playerVars: vars, events: {
            onReady: function (e) { send('onReady', 0); e.target.playVideo(); },
            onStateChange: function (e) { send('onStateChange', e.data); },
            onError: function (e) { send('onError', e.data); }
          }});
        }
        </script>
        <script src="https://www.youtube.com/iframe_api" onerror="send('api-failed', 0)"></script>
        </body></html>
        """
}

// Whether the host of the player resolves; any answer of the server counts.
@MainActor
func youtubeReachable() -> Bool {
    guard let url = URL(string: "https://www.youtube.com/iframe_api") else {
        return false
    }
    let box = Box()
    let task = URLSession.shared.dataTask(with: url) { _, _, error in
        if let error = error as? URLError, error.code == .cannotFindHost || error.code == .dnsLookupFailed {
            box.failure = describe(error)
        }
        box.done = true
    }
    task.resume()
    pumpUntil(10, { box.done })
    return box.failure == nil
}

@MainActor
func checkYouTube(_ report: Report, way: String) {
    startApplication()
    report.set("way", way)
    if !youtubeReachable() {
        report.set("word", "unreachable")
        return
    }
    let html = Player.page.replacingOccurrences(of: "VIDEO", with: Player.videoID)
    let work = NSTemporaryDirectory() + "round-c-youtube-\(getpid())"
    try? FileManager.default.createDirectory(atPath: work, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(atPath: work) }
    let handler = SchemeHandler(root: URL(fileURLWithPath: work, isDirectory: true))
    let page = Page(handler: way == "scheme" ? handler : nil, store: WKWebsiteDataStore.nonPersistent())
    var events: [JSON] = []
    var states: [Int] = []
    var errors: [Int] = []
    var ready = false
    page.onMessage = { message in
        guard let event = message["event"] as? String else {
            return
        }
        let data = (message["data"] as? NSNumber)?.intValue ?? 0
        if events.count < 30 {
            events.append(["event": event, "data": data])
        }
        if event == "onReady" {
            ready = true
        } else if event == "onStateChange" {
            states.append(data)
        } else if event == "onError" {
            errors.append(data)
        }
        report.set("events", events)
    }
    if way == "scheme" {
        try? html.write(toFile: work + "/youtube.html", atomically: true, encoding: .utf8)
        page.open(VirtualOrigin.origin + "/youtube.html")
    } else if let url = URL(string: "https://\(VirtualOrigin.host)/YouTubeContent.html") {
        _ = page.web.loadSimulatedRequest(URLRequest(url: url), responseHTML: html)
    }
    pump(25)
    report.set("events", events)
    report.set("ready", ready)
    // 1 is the player's state "playing".
    report.set("played", states.contains(1))
    if let code = errors.first {
        report.set("word", "error\(code)")
    } else {
        report.set("word", ready ? "ready" : "no-events")
    }
    report.set("location", orNull(page.evaluate("location.href").value as? String))
    report.set("page", page.facts())
    writePicture(screencapture(), to: "youtube-\(way).png")
    page.close()
}

// MARK: - stores

// One process that reads or writes a value in one website data store: what "stores" starts. "work" holds the served
// page and the two flag files by which the two simultaneous processes wait for each other.
@MainActor
func storeChild(_ report: Report, mode: String, name: String, work: String) {
    startApplication()
    var store = WKWebsiteDataStore.nonPersistent()
    if name != "none" {
        guard #available(macOS 14.0, *), let identifier = UUID(uuidString: name) else {
            report.set("error", "no store with an identifier")
            return
        }
        store = WKWebsiteDataStore(forIdentifier: identifier)
    }
    report.set("persistent", store.isPersistent)
    let handler = SchemeHandler(root: URL(fileURLWithPath: work + "/site", isDirectory: true))
    let page = Page(handler: handler, store: store)
    page.open(VirtualOrigin.origin + "/store.html")
    report.set("loaded", pumpUntil(15, { page.loadedAt != nil }))

    @MainActor
    func readValue(_ key: String) {
        let result = page.evaluate("localStorage.getItem('probe-store')")
        report.set(key, orNull(result.value as? String))
        if let failure = result.failure {
            report.set(key + "_failure", failure)
        }
    }
    @MainActor
    func writeValue(_ value: String) {
        let result = page.evaluate(
            "localStorage.setItem('probe-store', '" + value + "'); localStorage.getItem('probe-store')")
        report.set("wrote", (result.value as? String) == value)
        if let failure = result.failure {
            report.set("write_failure", failure)
        }
    }
    @MainActor
    func waitFor(_ flag: String) -> Bool {
        return pumpUntil(20, { FileManager.default.fileExists(atPath: work + "/" + flag) })
    }
    func raiseFlag(_ flag: String) {
        FileManager.default.createFile(atPath: work + "/" + flag, contents: nil)
    }

    switch mode {
    case "write":
        readValue("before")
        writeValue("first")
        // The value reaches the disk some time after it was set.
        pump(5)
    case "read":
        readValue("value")
    case "first":
        writeValue("first-process")
        pump(2)
        raiseFlag("first.flag")
        report.set("other_came", waitFor("second.flag"))
        pump(2)
        readValue("after")
    case "second":
        report.set("other_came", waitFor("first.flag"))
        readValue("sees")
        writeValue("second-process")
        pump(3)
        raiseFlag("second.flag")
        pump(6)
    default:
        break
    }
    page.close()
}

// The folders below ~/Library whose name holds the identifier of a store.
func foldersNamed(_ identifier: String) -> [String] {
    var found: [String] = []
    for top in ["Library/WebKit", "Library/Caches", "Library/HTTPStorages"] {
        guard let walk = FileManager.default.enumerator(atPath: NSHomeDirectory() + "/" + top) else {
            continue
        }
        while let name = walk.nextObject() as? String {
            if (name as NSString).lastPathComponent.lowercased().contains(identifier.lowercased()) {
                found.append("~/\(top)/\(name)")
                walk.skipDescendants()
            } else if walk.level > 4 {
                walk.skipDescendants()
            }
        }
    }
    return found
}

struct Child {
    let process: Process
    let output: Pipe
}

@MainActor
func startChild(_ mode: String, _ name: String, work: String) -> Child? {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
    process.arguments = ["store-child", mode, name, work]
    let output = Pipe()
    process.standardOutput = output
    do {
        try process.run()
    } catch {
        note("the child did not start: \(error)")
        return nil
    }
    return Child(process: process, output: output)
}

@MainActor
func finishChild(_ child: Child?) -> JSON {
    guard let child = child else {
        return ["error": "did not start"]
    }
    if !pumpUntil(50, { !child.process.isRunning }) {
        kill(child.process.processIdentifier, SIGKILL)
    }
    child.process.waitUntilExit()
    let data = child.output.fileHandleForReading.readDataToEndOfFile()
    guard let facts = (try? JSONSerialization.jsonObject(with: data)) as? JSON else {
        return ["error": "no result, exit \(child.process.terminationStatus)"]
    }
    return facts
}

@MainActor
func checkStores(_ report: Report) {
    startApplication()
    guard #available(macOS 14.0, *) else {
        report.set("error", "no store with an identifier before macOS 14")
        return
    }
    let identifier = UUID()
    let name = identifier.uuidString
    let work = NSTemporaryDirectory() + "round-c-stores-\(getpid())"
    try? FileManager.default.createDirectory(atPath: work + "/site", withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(atPath: work) }
    try? "<!doctype html><title>store</title><body>store</body>".write(
        toFile: work + "/site/store.html", atomically: true, encoding: .utf8)

    // One after the other.
    let written = finishChild(startChild("write", name, work: work))
    report.set("write", written)
    let again = finishChild(startChild("read", name, work: work))
    report.set("read", again)
    let kept = (again["value"] as? String) == "first"

    // At the same time.
    let first = startChild("first", name, work: work)
    let second = startChild("second", name, work: work)
    let firstFacts = finishChild(first)
    report.set("first", firstFacts)
    let secondFacts = finishChild(second)
    report.set("second", secondFacts)
    report.set("second_saw_first", (secondFacts["sees"] as? String) == "first-process")
    report.set("first_saw_second", (firstFacts["after"] as? String) == "second-process")
    let both = (secondFacts["loaded"] as? Bool) == true && (secondFacts["wrote"] as? Bool) == true
    let words: JSON = ["kept": kept ? "kept" : "lost", "two_at_once": both ? "shared" : "refused"]
    report.set("words", words)

    // A store that is not persistent: nothing survives.
    report.set("nonpersistent_write", finishChild(startChild("write", "none", work: work)))
    let empty = finishChild(startChild("read", "none", work: work))
    report.set("nonpersistent_read", empty)
    report.set("nonpersistent_survives", (empty["value"] as? String) == "first")

    report.set("folders", foldersNamed(name))
    // Push 1 crashed in the next call: this process had made no data store yet.
    _ = WKWebsiteDataStore.default()
    let listed = Box()
    WKWebsiteDataStore.fetchAllDataStoreIdentifiers { identifiers in
        listed.value = identifiers.contains(identifier)
        listed.done = true
    }
    pumpUntil(10, { listed.done })
    report.set("listed_before_remove", orNull(listed.value as? Bool))
    let removal = Box()
    WKWebsiteDataStore.remove(forIdentifier: identifier) { error in
        if let error = error {
            removal.failure = describe(error)
        }
        removal.done = true
    }
    let answered = pumpUntil(20, { removal.done })
    report.set("remove_answered", answered)
    report.set("remove_error", orNull(removal.failure))
    report.set("folders_after_remove", foldersNamed(name))
}

// MARK: - Main

@MainActor
func runCheck(_ arguments: [String]) -> Int32 {
    let name = arguments.count > 1 ? arguments[1] : ""
    let argument = arguments.count > 2 ? arguments[2] : ""
    // What "stores" starts.
    if name == "store-child" && arguments.count > 4 {
        let report = Report(check: name, keepPartial: false)
        startWatchdog(report, seconds: 45)
        storeChild(report, mode: argument, name: arguments[3], work: arguments[4])
        report.emit(ok: true)
        return 0
    }
    let limits: [String: Double] = [
        "fetch": 330, "origin": 90, "asks": 30, "themes": 420, "youtube": 55, "stores": 90,
    ]
    guard let limit = limits[name], name == "stores" || !argument.isEmpty else {
        note("usage: round-c-web fetch|origin|asks|themes <folder> | youtube scheme|simulated | stores")
        return 2
    }
    let report = Report(check: name)
    startWatchdog(report, seconds: limit)
    switch name {
    case "fetch": checkFetch(report, out: argument)
    case "origin": checkOrigin(report, folder: argument)
    case "asks": checkAsks(report, folder: argument)
    case "themes": checkThemes(report, folder: argument)
    case "youtube": checkYouTube(report, way: argument)
    case "stores": checkStores(report)
    default: break
    }
    report.emit(ok: true)
    return 0
}

let status = MainActor.assumeIsolated { runCheck(CommandLine.arguments) }
exit(status)
