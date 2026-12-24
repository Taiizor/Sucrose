// RoundCVideo.swift: the throwaway AVFoundation, capture and App Nap probe of Round C (plan 06-30, 06-CONTEXT D-20).
//
// It answers, on the GitHub-hosted macOS images, what the built-in player and the engines of Round C depend on. It is
// not product code, it is not built by Cargo and it is not a flag of any Sucrose binary. Only
// .github/workflows/macos-probe.yml compiles it (swiftc) and runs it: one process per check, each under a time limit.
// The videos are the ones xtask/data/macos-fixtures/MakeVideo.swift makes.
//
//     round-c-video avf <folder> <tone.avi>        what AVFoundation says to each file and whether it plays
//     round-c-video loop <tone.mp4> looper|seek    the longest time without a new frame over three loops
//     round-c-video covered <seconds> [tone.mp4]   a web page and a player uncovered, half and fully covered
//     round-c-video capture [tone.mp4]             what the window server's copy and screencapture show of them
//     round-c-video cover half|full <seconds>      an opaque window of another process over the screen, then it ends
//
// Output: exactly one JSON object on stdout for a check (keys "check", "ok" and the facts it could read), and notes on
// stderr. Every fact is also written at once to the file named by ROUND_C_PARTIAL, so that a check that is killed or
// crashes leaves what it had. The pictures go into the working directory. A check never waits for input. "ok" says
// that the check ran to its end, not that the answer is yes. "cover" prints nothing.

import AVFoundation
import AppKit
import CoreGraphics
import Foundation
import QuartzCore
import WebKit

typealias JSON = [String: Any]

// Where the workflow's videos are, seen from the folder a check works in.
enum Defaults {
    static let toneMovie = "../target/macos-video/tone.mp4"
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
    private let partial = ProcessInfo.processInfo.environment["ROUND_C_PARTIAL"]

    init(check: String) {
        facts = ["check": check, "program": "round-c-video"]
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

// What a completion handler or a notification hands back to the code that waits for it.
final class Box: @unchecked Sendable {
    var done = false
    var value: Any?
    var count = 0
    var failure: String?
}

func describe(_ error: Error) -> String {
    let underlying = error as NSError
    return String("\(underlying.domain) \(underlying.code): \(underlying.localizedDescription)".prefix(300))
}

func seconds(_ time: CMTime) -> Double {
    let value = CMTimeGetSeconds(time)
    return value.isFinite ? value : -1
}

func rounded(_ value: Double) -> Double {
    return (value * 100).rounded() / 100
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
func startApplication(_ policy: NSApplication.ActivationPolicy) {
    let app = NSApplication.shared
    app.setActivationPolicy(policy)
    app.finishLaunching()
    pump(0.5)
}

// A window as the desktop surface is made (crates/sucrose-platform/src/os_macos/surface.rs), with a layer-backed view.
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
    let view = NSView(frame: NSRect(origin: .zero, size: frame.size))
    view.wantsLayer = true
    window.contentView = view
    return window
}

@MainActor
func closeWindow(_ window: NSWindow) {
    window.orderOut(nil)
    window.close()
    pump(0.5)
}

// The player's layer over the whole of a window made by desktopWindow.
@MainActor
func addPlayerLayer(_ player: AVPlayer, to window: NSWindow) -> AVPlayerLayer {
    let layer = AVPlayerLayer(player: player)
    layer.videoGravity = .resizeAspect
    if let view = window.contentView {
        layer.frame = view.bounds
        view.layer?.addSublayer(layer)
    }
    return layer
}

@MainActor
func addWebView(_ html: String, to window: NSWindow) -> WKWebView {
    let configuration = WKWebViewConfiguration()
    configuration.mediaTypesRequiringUserActionForPlayback = []
    let frame = window.contentView?.bounds ?? .zero
    let web = WKWebView(frame: frame, configuration: configuration)
    window.contentView?.addSubview(web)
    web.loadHTMLString(html, baseURL: nil)
    return web
}

// Runs one script and waits for its value.
@MainActor
func evaluate(_ web: WKWebView, _ script: String) -> Any? {
    let box = Box()
    web.evaluateJavaScript(script) { result, error in
        box.value = result
        if let error = error {
            box.failure = describe(error)
        }
        box.done = true
    }
    if !pumpUntil(5, { box.done }) {
        note("no answer of the page in 5 s")
    }
    if let failure = box.failure {
        note("script failed: \(failure)")
    }
    return box.value
}

// The process identifiers and layers of the windows on screen; no title is read.
func onScreenWindows() -> [(pid: Int, layer: Int)] {
    let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [JSON]) ?? []
    return list.map { info in
        return (
            pid: (info[kCGWindowOwnerPID as String] as? Int) ?? 0,
            layer: (info[kCGWindowLayer as String] as? Int) ?? 0)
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
// The picture is kept in the working directory under "name".
@MainActor
func screencapture(_ name: String) -> CGImage? {
    try? FileManager.default.removeItem(atPath: name)
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    process.arguments = ["-x", "-D", "1", name]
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
    guard let data = FileManager.default.contents(atPath: name) else {
        note("screencapture: no picture, exit \(process.terminationStatus)")
        return nil
    }
    return NSBitmapImageRep(data: data)?.cgImage
}

// The sRGB value (0...1) of the pixel at a fraction of an image, counted from its top left corner.
func pixel(_ image: CGImage, _ x: Double, _ y: Double) -> [Double]? {
    let spot = CGRect(x: Int(Double(image.width) * x), y: Int(Double(image.height) * y), width: 1, height: 1)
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
    return [rounded(Double(bytes[0]) / 255), rounded(Double(bytes[1]) / 255), rounded(Double(bytes[2]) / 255)]
}

func near(_ read: [Double]?, _ expected: [Double]) -> Bool {
    guard let read = read else {
        return false
    }
    return zip(read, expected).allSatisfy { abs($0 - $1) <= 0.25 }
}

// "held" when the left half is red and the right half blue (above the bar at the bottom), "black" when a picture came
// without them, "none" when no picture came.
func pictureWord(_ image: CGImage?, into facts: inout JSON, key: String) -> String {
    guard let image = image else {
        return "none"
    }
    let left = pixel(image, 0.25, 0.4)
    let right = pixel(image, 0.75, 0.4)
    facts[key + "_left"] = orNull(left)
    facts[key + "_right"] = orNull(right)
    facts[key + "_size"] = "\(image.width)x\(image.height)"
    return near(left, [1, 0, 0]) && near(right, [0, 0, 1]) ? "held" : "black"
}

// MARK: - avf

@MainActor
func tryFile(_ path: String) -> JSON {
    var facts: JSON = [:]
    let asset = AVURLAsset(url: URL(fileURLWithPath: path))
    let box = Box()
    Task {
        do {
            box.value = try await asset.load(.isPlayable)
        } catch {
            box.failure = describe(error)
        }
        box.done = true
    }
    facts["load_answered"] = pumpUntil(10, { box.done })
    facts["playable"] = orNull(box.value as? Bool)
    facts["load_error"] = orNull(box.failure)

    let window = desktopWindow(NSRect(x: 100, y: 100, width: 640, height: 360))
    let item = AVPlayerItem(asset: asset)
    let player = AVPlayer(playerItem: item)
    let layer = addPlayerLayer(player, to: window)
    window.orderFrontRegardless()
    player.play()
    pump(3)
    switch item.status {
    case .readyToPlay: facts["status"] = "ready"
    case .failed: facts["status"] = "failed"
    case .unknown: facts["status"] = "unknown"
    @unknown default: facts["status"] = "other"
    }
    if let error = item.error as NSError? {
        facts["error_domain"] = error.domain
        facts["error_code"] = error.code
        facts["underlying"] = orNull((error.userInfo[NSUnderlyingErrorKey] as? NSError).map { describe($0) })
    }
    facts["player_error"] = orNull(player.error.map { describe($0) })
    facts["presentation_size"] = "\(item.presentationSize.width)x\(item.presentationSize.height)"
    facts["ready_for_display"] = layer.isReadyForDisplay
    facts["current_time"] = rounded(seconds(player.currentTime()))
    player.pause()
    player.replaceCurrentItem(with: nil)
    closeWindow(window)
    return facts
}

@MainActor
func checkAvf(_ report: Report, folder: String, avi: String) {
    startApplication(.accessory)
    let names = [
        "tone.mp4", "silent.mp4", "odd.mp4", "rotated.mp4", "short.mp4", "vfr.mp4", "header.webm", "webm-named.mp4",
    ]
    var files: [(name: String, path: String)] = names.map { (name: $0, path: folder + "/" + $0) }
    files.append((name: "tone.avi", path: avi))
    var played: [String: String] = [:]
    for file in files {
        if !FileManager.default.fileExists(atPath: file.path) {
            report.set(file.name, "no file")
            played[file.name] = "unknown"
            continue
        }
        let facts = tryFile(file.path)
        report.set(file.name, facts)
        let time = (facts["current_time"] as? Double) ?? 0
        // A file whose sound plays without its picture does not count.
        let shown = (facts["ready_for_display"] as? Bool) == true
        played[file.name] = (facts["status"] as? String) == "ready" && time > 0.3 && shown ? "yes" : "no"
    }
    let webm = [played["header.webm"], played["webm-named.mp4"]].contains("yes") ? "yes" : "no"
    let words: JSON = [
        "h264": played["tone.mp4"] ?? "unknown", "avi": played["tone.avi"] ?? "unknown",
        "webm": played["header.webm"] == "unknown" ? "unknown" : webm,
    ]
    report.set("words", words)
}

// MARK: - loop

// The new frames a player item gave, and the longest time without one.
@MainActor
final class FrameWatch {
    private var outputs: [ObjectIdentifier: (item: AVPlayerItem, output: AVPlayerItemVideoOutput)] = [:]
    private var last: Double?
    private(set) var frames = 0
    private(set) var longest = 0.0
    private(set) var long: [Double] = []

    func attach(_ item: AVPlayerItem) {
        if outputs[ObjectIdentifier(item)] != nil {
            return
        }
        let output = AVPlayerItemVideoOutput(
            pixelBufferAttributes: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA])
        item.add(output)
        outputs[ObjectIdentifier(item)] = (item: item, output: output)
    }

    func poll(_ item: AVPlayerItem?) {
        guard let item = item else {
            return
        }
        attach(item)
        guard let output = outputs[ObjectIdentifier(item)]?.output else {
            return
        }
        let now = CACurrentMediaTime()
        let time = output.itemTime(forHostTime: now)
        if !output.hasNewPixelBuffer(forItemTime: time) {
            return
        }
        _ = output.copyPixelBuffer(forItemTime: time, itemTimeForDisplay: nil)
        if let last = last {
            let gap = now - last
            longest = max(longest, gap)
            if gap > 0.1 && long.count < 20 {
                long.append((gap * 1000).rounded())
            }
        }
        last = now
        frames += 1
    }

    // The time of the last frame is kept, so a gap that spans the change is counted.
    func reset() {
        frames = 0
        longest = 0
        long = []
    }

    func facts() -> JSON {
        return ["frames": frames, "longest_gap_ms": (longest * 1000).rounded(), "gaps_over_100_ms": long]
    }
}

// Looks for a new frame every 4 ms while the run loop serves the player.
@MainActor
func watchFrames(_ duration: Double, _ watch: FrameWatch, item: () -> AVPlayerItem?, done: () -> Bool) {
    let deadline = Date(timeIntervalSinceNow: duration)
    while Date() < deadline && !done() {
        autoreleasepool {
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.004))
            watch.poll(item())
        }
    }
}

// The player item refuses a template whose duration is not known yet.
@MainActor
func loadedAsset(_ path: String) -> (asset: AVURLAsset, duration: Double) {
    let asset = AVURLAsset(url: URL(fileURLWithPath: path))
    let box = Box()
    Task {
        do {
            let duration = try await asset.load(.duration)
            box.value = seconds(duration)
        } catch {
            box.failure = describe(error)
        }
        box.done = true
    }
    pumpUntil(10, { box.done })
    if let failure = box.failure {
        note("duration: \(failure)")
    }
    return (asset, (box.value as? Double) ?? 0)
}

@MainActor
func loopWithLooper(_ report: Report, asset: AVURLAsset) {
    let window = desktopWindow(NSRect(x: 100, y: 100, width: 640, height: 360))
    let queue = AVQueuePlayer()
    let looper = AVPlayerLooper(player: queue, templateItem: AVPlayerItem(asset: asset))
    pumpUntil(10, { looper.status == .ready || looper.status == .failed })
    if looper.status == .failed {
        report.set("error", orNull(looper.error.map { describe($0) }))
        return
    }
    report.set("replicas", looper.loopingPlayerItems.count)
    let watch = FrameWatch()
    for item in looper.loopingPlayerItems {
        watch.attach(item)
    }
    _ = addPlayerLayer(queue, to: window)
    window.orderFrontRegardless()
    queue.play()
    watchFrames(30, watch, item: { queue.currentItem }, done: { looper.loopCount >= 3 })
    // The first frames of the fourth round belong to the third change.
    watchFrames(1.5, watch, item: { queue.currentItem }, done: { false })
    report.set("loops", looper.loopCount)
    report.set("looping", watch.facts())
    report.set("longest_gap_ms", (watch.longest * 1000).rounded())

    // What ending one looper and starting the next does to the picture. Last, because it may end the program.
    report.set("new_looper", "started")
    watch.reset()
    looper.disableLooping()
    let next = AVPlayerLooper(player: queue, templateItem: AVPlayerItem(asset: asset))
    watchFrames(9, watch, item: { queue.currentItem }, done: { false })
    var after = watch.facts()
    after["queued_items"] = queue.items().count
    after["has_current_item"] = queue.currentItem != nil
    after["rate"] = Double(queue.rate)
    after["ready"] = next.status == .ready
    after["failed"] = next.status == .failed
    after["error"] = orNull(next.error.map { describe($0) })
    after["loops"] = next.loopCount
    report.set("new_looper", after)
    next.disableLooping()
    queue.pause()
    closeWindow(window)
}

@MainActor
func loopWithSeek(_ report: Report, asset: AVURLAsset) {
    let window = desktopWindow(NSRect(x: 100, y: 100, width: 640, height: 360))
    let item = AVPlayerItem(asset: asset)
    let player = AVPlayer(playerItem: item)
    player.actionAtItemEnd = AVPlayer.ActionAtItemEnd.none
    let ends = Box()
    let token = NotificationCenter.default.addObserver(
        forName: AVPlayerItem.didPlayToEndTimeNotification, object: item, queue: .main
    ) { _ in
        ends.count += 1
        MainActor.assumeIsolated {
            player.seek(to: .zero, toleranceBefore: .zero, toleranceAfter: .zero)
        }
    }
    let watch = FrameWatch()
    watch.attach(item)
    _ = addPlayerLayer(player, to: window)
    window.orderFrontRegardless()
    player.play()
    watchFrames(30, watch, item: { item }, done: { ends.count >= 3 })
    watchFrames(1.5, watch, item: { item }, done: { false })
    report.set("loops", ends.count)
    report.set("looping", watch.facts())
    report.set("longest_gap_ms", (watch.longest * 1000).rounded())
    NotificationCenter.default.removeObserver(token)
    player.pause()
    closeWindow(window)
}

@MainActor
func checkLoop(_ report: Report, movie: String, way: String) {
    startApplication(.accessory)
    report.set("way", way)
    if !FileManager.default.fileExists(atPath: movie) {
        report.set("error", "no file")
        return
    }
    let loaded = loadedAsset(movie)
    report.set("duration", rounded(loaded.duration))
    if loaded.duration <= 0 {
        report.set("error", "no duration")
        return
    }
    if way == "looper" {
        loopWithLooper(report, asset: loaded.asset)
    } else {
        loopWithSeek(report, asset: loaded.asset)
    }
}

// MARK: - covered

enum CounterPage {
    // Animation frames, timer ticks and a running oscillator, counted by the page itself.
    static let html = """
        <!doctype html>
        <html><body style="margin:0;background:#204060;color:#fff"><div id="box">counting</div>
        <script>
        var raf = 0, interval = 0;
        function frame() { raf++; document.getElementById('box').textContent = raf; requestAnimationFrame(frame); }
        requestAnimationFrame(frame);
        setInterval(function () { interval++; }, 100);
        var context = new (window.AudioContext || window.webkitAudioContext)();
        var oscillator = context.createOscillator();
        var gain = context.createGain();
        gain.gain.value = 0.01;
        oscillator.connect(gain);
        gain.connect(context.destination);
        oscillator.start();
        function facts() {
          return JSON.stringify({raf: raf, interval: interval, visibility: document.visibilityState,
            audio: context.state, audioTime: context.currentTime, now: performance.now()});
        }
        </script></body></html>
        """
}

// The 50 ms timer of the process: how often it fired and the longest time it did not.
final class TickWatch: @unchecked Sendable {
    private var last = CACurrentMediaTime()
    private(set) var count = 0
    private(set) var longest = 0.0

    func tick() {
        let now = CACurrentMediaTime()
        longest = max(longest, now - last)
        last = now
        count += 1
    }

    func reset() {
        last = CACurrentMediaTime()
        count = 0
        longest = 0
    }
}

struct Subjects {
    let web: WKWebView
    let webWindow: NSWindow
    let player: AVPlayer
    let playerWindow: NSWindow
    let movieSeconds: Double
    let ends: Box
    let ticks: TickWatch

    // How far the player got since it started, over every loop.
    @MainActor
    var played: Double {
        return Double(ends.count) * movieSeconds + max(seconds(player.currentTime()), 0)
    }
}

@MainActor
func pageFacts(_ web: WKWebView) -> JSON {
    guard let text = evaluate(web, "facts()") as? String,
        let facts = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? JSON
    else {
        return [:]
    }
    return facts
}

func difference(_ before: JSON, _ after: JSON, _ key: String) -> Double? {
    guard let first = before[key] as? NSNumber, let last = after[key] as? NSNumber else {
        return nil
    }
    return last.doubleValue - first.doubleValue
}

@MainActor
func measurePhase(_ duration: Double, _ subjects: Subjects) -> JSON {
    let before = pageFacts(subjects.web)
    let playedBefore = subjects.played
    subjects.ticks.reset()
    let start = Date()
    pump(duration)
    let elapsed = -start.timeIntervalSinceNow
    let longest = subjects.ticks.longest
    let count = subjects.ticks.count
    let playedAfter = subjects.played
    let after = pageFacts(subjects.web)
    var facts: JSON = [
        "seconds": rounded(elapsed),
        "player_advanced": rounded(playedAfter - playedBefore),
        "timer_longest_ms": (longest * 1000).rounded(),
        "timer_per_s": rounded(Double(count) / elapsed),
        "web_window_visible": subjects.webWindow.occlusionState.contains(.visible),
        "player_window_visible": subjects.playerWindow.occlusionState.contains(.visible),
        "page_answered": !after.isEmpty,
        "visibility": orNull(after["visibility"] as? String),
        "audio": orNull(after["audio"] as? String),
    ]
    // The page's own clock, so that the time the questions take is not counted as frames lost.
    if let milliseconds = difference(before, after, "now"), milliseconds > 0 {
        let span = milliseconds / 1000
        facts["frames_per_s"] = orNull(difference(before, after, "raf").map { rounded($0 / span) })
        facts["ticks_per_s"] = orNull(difference(before, after, "interval").map { rounded($0 / span) })
        facts["audio_advanced"] = orNull(difference(before, after, "audioTime").map { rounded($0) })
    }
    return facts
}

// The covering window, a second process of this program. It ends by itself after "duration".
@MainActor
func startCover(_ kind: String, duration: Double) -> (process: Process, appeared: Bool)? {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
    process.arguments = ["cover", kind, String(duration)]
    process.standardOutput = FileHandle.standardError
    do {
        try process.run()
    } catch {
        note("the covering program did not start: \(error)")
        return nil
    }
    let pid = Int(process.processIdentifier)
    let appeared = pumpUntil(10, { onScreenWindows().contains { $0.pid == pid && $0.layer == 0 } })
    pump(1)
    return (process, appeared)
}

@MainActor
func stopCover(_ cover: (process: Process, appeared: Bool)?) {
    guard let process = cover?.process else {
        return
    }
    process.terminate()
    if !pumpUntil(5, { !process.isRunning }) {
        kill(process.processIdentifier, SIGKILL)
    }
    process.waitUntilExit()
}

@MainActor
func coveredPhase(_ kind: String, _ duration: Double, _ subjects: Subjects) -> JSON {
    let cover = startCover(kind, duration: duration + 20)
    var facts = measurePhase(duration, subjects)
    let appeared: Bool = cover?.appeared ?? false
    facts["cover_appeared"] = appeared
    stopCover(cover)
    return facts
}

// "none", or the longest time the 50 ms timer did not fire when it is over 100 ms.
func appNapWord(_ phase: JSON) -> Any {
    let gap = (phase["timer_longest_ms"] as? Double) ?? -1
    if gap > 100 {
        return gap
    }
    return gap < 0 ? "unknown" : "none"
}

@MainActor
func checkCovered(_ report: Report, duration: Double, movie: String) {
    startApplication(.accessory)
    guard let screen = NSScreen.screens.first?.frame else {
        report.set("error", "no screen")
        return
    }
    // Side by side, so that neither desktop window covers the other; the half cover takes the top half of both.
    let half = screen.width / 2
    let webWindow = desktopWindow(NSRect(x: screen.minX, y: screen.minY, width: half, height: screen.height))
    let playerWindow = desktopWindow(NSRect(x: screen.minX + half, y: screen.minY, width: half, height: screen.height))
    let web = addWebView(CounterPage.html, to: webWindow)
    let hasMovie = FileManager.default.fileExists(atPath: movie)
    report.set("tone_mp4", hasMovie)
    let loaded = loadedAsset(movie)
    let item = AVPlayerItem(asset: loaded.asset)
    let player = AVPlayer(playerItem: item)
    player.actionAtItemEnd = AVPlayer.ActionAtItemEnd.none
    let ends = Box()
    let token = NotificationCenter.default.addObserver(
        forName: AVPlayerItem.didPlayToEndTimeNotification, object: item, queue: .main
    ) { _ in
        ends.count += 1
        MainActor.assumeIsolated {
            player.seek(to: .zero)
        }
    }
    _ = addPlayerLayer(player, to: playerWindow)
    webWindow.orderFrontRegardless()
    playerWindow.orderFrontRegardless()
    player.play()

    let ticks = TickWatch()
    let timer = DispatchSource.makeTimerSource(queue: .main)
    timer.schedule(deadline: .now(), repeating: .milliseconds(50), leeway: .milliseconds(1))
    timer.setEventHandler { ticks.tick() }
    timer.resume()
    pump(3)
    let subjects = Subjects(
        web: web, webWindow: webWindow, player: player, playerWindow: playerWindow,
        movieSeconds: loaded.duration, ends: ends, ticks: ticks)

    let uncovered = measurePhase(10, subjects)
    report.set("uncovered", uncovered)
    report.set("half", coveredPhase("half", 10, subjects))
    let full = coveredPhase("full", duration, subjects)
    report.set("full", full)
    report.set("uncovered_again", measurePhase(5, subjects))
    // Again without any sound: App Nap spares a process that is heard and WebKit a page that is, and a wallpaper is
    // usually silent.
    _ = evaluate(web, "oscillator.stop(); context.suspend(); 0")
    player.replaceCurrentItem(with: nil)
    let silent = coveredPhase("full", duration, subjects)
    report.set("full_silent", silent)
    let activity = ProcessInfo.processInfo.beginActivity(
        options: .userInitiatedAllowingIdleSystemSleep, reason: "probe: a wallpaper plays")
    let held = coveredPhase("full", duration, subjects)
    report.set("full_silent_with_activity", held)
    ProcessInfo.processInfo.endActivity(activity)

    // A phase whose covering window never appeared says nothing about a covered one.
    let fullCovered = (full["cover_appeared"] as? Bool) == true
    let silentCovered = (silent["cover_appeared"] as? Bool) == true
    let uncoveredFrames = (uncovered["frames_per_s"] as? Double) ?? 0
    let advanced = (full["player_advanced"] as? Double) ?? 0
    let hidden: Bool = (uncovered["visibility"] as? String) == "hidden" || uncoveredFrames < 5
    var avf = "unknown"
    if hasMovie && fullCovered {
        avf = advanced > duration / 2 ? "plays" : "stops"
    }
    var words: JSON = [:]
    words["full_frames_per_s"] = fullCovered ? orNull(full["frames_per_s"]) : "unknown"
    words["full_ticks_per_s"] = fullCovered ? orNull(full["ticks_per_s"]) : "unknown"
    words["full_silent_frames_per_s"] = silentCovered ? orNull(silent["frames_per_s"]) : "unknown"
    words["full_silent_ticks_per_s"] = silentCovered ? orNull(silent["ticks_per_s"]) : "unknown"
    words["uncovered_hidden_or_slow"] = hidden
    words["avf"] = avf
    words["app_nap_gap_ms"] = fullCovered ? appNapWord(full) : "unknown"
    words["app_nap_gap_silent_ms"] = silentCovered ? appNapWord(silent) : "unknown"
    report.set("words", words)

    timer.cancel()
    NotificationCenter.default.removeObserver(token)
    player.pause()
    closeWindow(webWindow)
    closeWindow(playerWindow)
}

// MARK: - capture

enum TwoColourPage {
    static let html = """
        <!doctype html>
        <html><body style="margin:0;display:flex;width:100vw;height:100vh">
        <div style="flex:1;background:#f00"></div><div style="flex:1;background:#00f"></div>
        </body></html>
        """
}

// The window server's copy (the route of the held frame) gives the verdict; the word for screencapture stands beside
// it.
@MainActor
func captureBoth(_ window: NSWindow, name: String) -> JSON {
    var facts: JSON = [:]
    let own = pictureWord(ownWindowImage(window.windowNumber), into: &facts, key: "own")
    facts["verdict"] = own
    var cut: CGImage?
    if let display = screencapture("capture-\(name).png"), let screen = NSScreen.screens.first?.frame {
        let scale = Double(display.width) / Double(screen.width)
        let frame = window.frame
        cut = display.cropping(
            to: CGRect(
                x: Double(frame.minX - screen.minX) * scale, y: Double(screen.maxY - frame.maxY) * scale,
                width: Double(frame.width) * scale, height: Double(frame.height) * scale))
    }
    let shown = pictureWord(cut, into: &facts, key: "screen")
    facts["screen"] = shown
    return facts
}

@MainActor
func checkCapture(_ report: Report, movie: String) {
    startApplication(.accessory)
    report.set("preflight_screen_capture", CGPreflightScreenCaptureAccess())
    let frame = NSRect(x: 100, y: 100, width: 640, height: 360)

    let webWindow = desktopWindow(frame)
    let web = addWebView(TwoColourPage.html, to: webWindow)
    webWindow.orderFrontRegardless()
    pump(3)
    report.set("web", captureBoth(webWindow, name: "web"))
    web.isHidden = true
    pump(2)
    report.set("web_hidden", captureBoth(webWindow, name: "web-hidden"))
    closeWindow(webWindow)

    if !FileManager.default.fileExists(atPath: movie) {
        report.set("player", "no file")
        return
    }
    let playerWindow = desktopWindow(frame)
    let player = AVPlayer(url: URL(fileURLWithPath: movie))
    let layer = addPlayerLayer(player, to: playerWindow)
    playerWindow.orderFrontRegardless()
    player.play()
    pump(2)
    report.set("ready_for_display", layer.isReadyForDisplay)
    report.set("player", captureBoth(playerWindow, name: "player"))
    player.replaceCurrentItem(with: nil)
    pump(2)
    report.set("player_item_removed", captureBoth(playerWindow, name: "player-removed"))
    closeWindow(playerWindow)
}

// MARK: - cover

// An opaque normal window over the top half or the whole of the main screen for "duration", then the program ends.
@MainActor
func runCover(_ kind: String, duration: Double) {
    DispatchQueue.global().asyncAfter(deadline: .now() + duration) { _exit(0) }
    startApplication(.regular)
    guard let screen = NSScreen.screens.first?.frame else {
        return
    }
    var frame = screen
    if kind == "half" {
        frame = NSRect(x: screen.minX, y: screen.midY, width: screen.width, height: screen.height / 2)
    }
    let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.isOpaque = true
    window.hasShadow = false
    window.backgroundColor = NSColor.gray
    window.setFrame(frame, display: true)
    window.orderFrontRegardless()
    NSApplication.shared.activate(ignoringOtherApps: true)
    pump(duration)
}

// MARK: - Main

@MainActor
func runCheck(_ arguments: [String]) -> Int32 {
    let name = arguments.count > 1 ? arguments[1] : ""
    let first = arguments.count > 2 ? arguments[2] : ""
    let second = arguments.count > 3 ? arguments[3] : ""
    let usage = "usage: round-c-video avf <folder> <tone.avi> | loop <tone.mp4> looper|seek"
        + " | covered <seconds> [tone.mp4] | capture [tone.mp4] | cover half|full <seconds>"
    if name == "cover", let duration = Double(second) {
        runCover(first, duration: duration)
        return 0
    }
    let report = Report(check: name)
    switch name {
    case "avf" where !second.isEmpty:
        startWatchdog(report, seconds: 90)
        checkAvf(report, folder: first, avi: second)
    case "loop" where !second.isEmpty:
        startWatchdog(report, seconds: 60)
        checkLoop(report, movie: first, way: second)
    case "covered" where Double(first) != nil:
        let duration = Double(first) ?? 30
        startWatchdog(report, seconds: 60 + 4 * duration)
        checkCovered(report, duration: duration, movie: second.isEmpty ? Defaults.toneMovie : second)
    case "capture":
        startWatchdog(report, seconds: 45)
        checkCapture(report, movie: first.isEmpty ? Defaults.toneMovie : first)
    default:
        note(usage)
        return 2
    }
    report.emit(ok: true)
    return 0
}

let status = MainActor.assumeIsolated { runCheck(CommandLine.arguments) }
exit(status)
