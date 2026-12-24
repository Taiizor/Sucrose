// RoundCVlc.swift: the throwaway libVLC probe of Round C (plan 06-31, 06-CONTEXT D-54).
//
// It answers, on the GitHub-hosted macOS images, whether libVLC 3.0.24 out of VideoLAN's dmg draws into a plain NSView
// of a desktop-level window when VLC_PLUGIN_PATH names its plugins, what the window server's copy shows of it, and
// whether stopping the player returns. It is not product code, it is not built by Cargo and it is not a flag of any
// Sucrose binary. Only .github/workflows/macos-probe.yml compiles it (swiftc, run path @executable_path/vlc) and runs
// it: one process per check, each under a time limit. The library is loaded at run time, as the engine loads it.
//
//     round-c-vlc play <folder> <file>        play, the picture, the volume, the libvlccore symbols, stop on a thread
//     round-c-vlc stop-main <folder> <file>   play, then stop on the main thread
//
// <folder> holds libvlc.dylib, libvlccore.dylib and plugins/. With ROUND_C_GL=<RoundCSoftGl library> the program starts
// itself again with that library inserted, so that libVLC gets Apple's software renderer; the word "gl" says which run
// a result came from.
//
// Output: exactly one JSON object on stdout (keys "check", "ok", "words" and the facts), notes on stderr. Every fact is
// also written at once to the file named by ROUND_C_PARTIAL, so that a check that is killed or crashes leaves what it
// had. The pictures go into the working directory. A check never waits for input. "ok" says that the check ran to its
// end, not that the answer is yes.

import AppKit
import CoreGraphics
import Foundation

typealias JSON = [String: Any]

// The options of the instance: INSTANCE_OPTIONS of crates/sucrose-engine-vlc/src/options.rs.
let instanceOptions = [
    "--ignore-config", "--no-lua", "--no-metadata-network-access", "--no-sub-autodetect-file",
    "--no-video-title-show", "--no-osd", "--no-spu", "--no-stats", "--no-drop-late-frames", "--no-snapshot-preview",
    "--video-filter=adjust", "--no-disable-screensaver", "--quiet",
]

// The media options of a looping wallpaper that may decode on the GPU (media_options of the same file).
let mediaOptions = [":input-repeat=65535", ":avcodec-hw=any"]

// The libvlccore functions the player looks up (SYMBOLS of crates/sucrose-engine-vlc/src/vlccore.rs).
let coreSymbols = ["var_Type", "var_SetChecked", "var_GetChecked", "vlc_list_children", "vlc_list_release"]

// libvlc_Playing and libvlc_MediaPlayerPlaying of the 3.0 headers.
let statePlaying: Int32 = 3
let eventPlaying: Int32 = 0x104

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
    private var words: [String: String] = [:]
    private var printed = false
    private let partial = ProcessInfo.processInfo.environment["ROUND_C_PARTIAL"]
    // The real standard output; whatever the library prints there goes to the notes.
    private let result: Int32

    init(check: String) {
        facts = ["check": check, "program": "round-c-vlc"]
        result = dup(1)
        dup2(2, 1)
    }

    private func save() {
        guard let partial = partial else {
            return
        }
        var copy = facts
        copy["ok"] = false
        copy["partial"] = true
        try? jsonLine(copy).write(to: URL(fileURLWithPath: partial), options: .atomic)
    }

    func set(_ key: String, _ value: Any) {
        lock.lock()
        defer { lock.unlock() }
        facts[key] = value
        note("\(key) = \(value)")
        save()
    }

    func word(_ key: String, _ value: String) {
        lock.lock()
        defer { lock.unlock() }
        words[key] = value
        facts["words"] = words
        note("word \(key) = \(value)")
        save()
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
        let line = jsonLine(facts)
        line.withUnsafeBytes { buffer in
            _ = write(result, buffer.baseAddress, buffer.count)
        }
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

// What another thread hands back to the code that waits for it.
final class Box: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false

    var done: Bool {
        get {
            lock.lock()
            defer { lock.unlock() }
            return value
        }
        set {
            lock.lock()
            defer { lock.unlock() }
            value = newValue
        }
    }
}

// What the log and event callbacks collect on libVLC's threads.
final class Collected: @unchecked Sendable {
    private let lock = NSLock()
    private var modules: [String] = []
    private var errors: [String] = []
    private var playing: Double?

    func message(_ level: Int32, _ module: String, _ text: String) {
        lock.lock()
        defer { lock.unlock() }
        // "using vout display module "..."": which module libVLC took for each job.
        if text.hasPrefix("using "), text.contains(" module "), !modules.contains(text), modules.count < 60 {
            modules.append(text)
        }
        // LIBVLC_ERROR is 4.
        if level >= 4, errors.count < 20 {
            errors.append(String("\(module): \(text)".prefix(200)))
        }
    }

    func played() {
        lock.lock()
        defer { lock.unlock() }
        if playing == nil {
            playing = ProcessInfo.processInfo.systemUptime
        }
    }

    var playingAt: Double? {
        lock.lock()
        defer { lock.unlock() }
        return playing
    }

    var snapshot: (modules: [String], errors: [String]) {
        lock.lock()
        defer { lock.unlock() }
        return (modules, errors)
    }
}

enum Shared {
    static let collected = Collected()
}

// MARK: - The library

typealias Instance = OpaquePointer
typealias Player = OpaquePointer
typealias Media = OpaquePointer

// va_list is passed as one pointer on both architectures, so it is carried as one to vsnprintf.
typealias Format = @convention(c) (UnsafeMutablePointer<CChar>?, Int, UnsafePointer<CChar>?, UnsafeMutableRawPointer?)
    -> Int32
typealias LogCallback = @convention(c) (
    UnsafeMutableRawPointer?, Int32, OpaquePointer?, UnsafePointer<CChar>?, UnsafeMutableRawPointer?
) -> Void
typealias EventCallback = @convention(c) (UnsafeRawPointer?, UnsafeMutableRawPointer?) -> Void
typealias LogContext = @convention(c) (
    OpaquePointer?, UnsafeMutablePointer<UnsafePointer<CChar>?>?, UnsafeMutablePointer<UnsafePointer<CChar>?>?,
    UnsafeMutablePointer<UInt32>?
) -> Void

func look<T>(_ handle: UnsafeMutableRawPointer?, _ name: String, as type: T.Type) -> T? {
    guard let pointer = dlsym(handle, name) else {
        note("missing symbol \(name)")
        return nil
    }
    return unsafeBitCast(pointer, to: T.self)
}

enum Log {
    // Set before the callback is registered and only read by it. RTLD_DEFAULT is the pointer -2.
    static let format = look(UnsafeMutableRawPointer(bitPattern: -2), "vsnprintf", as: Format.self)
    static var context: LogContext?
}

let onLog: LogCallback = { _, level, context, format, arguments in
    var buffer = [CChar](repeating: 0, count: 512)
    buffer.withUnsafeMutableBufferPointer { space in
        _ = Log.format?(space.baseAddress, space.count, format, arguments)
    }
    var module: UnsafePointer<CChar>?
    Log.context?(context, &module, nil, nil)
    let name = module.map { String(cString: $0) } ?? ""
    Shared.collected.message(level, name, String(cString: buffer))
}

let onEvent: EventCallback = { _, _ in
    Shared.collected.played()
}

struct Vlc {
    let new: @convention(c) (Int32, UnsafePointer<UnsafePointer<CChar>?>?) -> Instance?
    let release: @convention(c) (Instance) -> Void
    let version: @convention(c) () -> UnsafePointer<CChar>?
    let errorText: @convention(c) () -> UnsafePointer<CChar>?
    let logSet: @convention(c) (Instance, LogCallback, UnsafeMutableRawPointer?) -> Void
    let logUnset: @convention(c) (Instance) -> Void
    let mediaNewPath: @convention(c) (Instance, UnsafePointer<CChar>) -> Media?
    let mediaAddOption: @convention(c) (Media, UnsafePointer<CChar>) -> Void
    let mediaRelease: @convention(c) (Media) -> Void
    let playerNew: @convention(c) (Media) -> Player?
    let playerRelease: @convention(c) (Player) -> Void
    let setNsobject: @convention(c) (Player, UnsafeMutableRawPointer?) -> Void
    let play: @convention(c) (Player) -> Int32
    let stop: @convention(c) (Player) -> Void
    let state: @convention(c) (Player) -> Int32
    let time: @convention(c) (Player) -> Int64
    let hasVout: @convention(c) (Player) -> UInt32
    let eventManager: @convention(c) (Player) -> OpaquePointer?
    let eventAttach: @convention(c) (OpaquePointer, Int32, EventCallback, UnsafeMutableRawPointer?) -> Int32
    let setVolume: @convention(c) (Player, Int32) -> Int32
    let getVolume: @convention(c) (Player) -> Int32

    init?(_ handle: UnsafeMutableRawPointer) {
        typealias Text = @convention(c) () -> UnsafePointer<CChar>?
        typealias OfPlayer = @convention(c) (Player) -> Void
        guard
            let new = look(
                handle, "libvlc_new",
                as: (@convention(c) (Int32, UnsafePointer<UnsafePointer<CChar>?>?) -> Instance?).self),
            let release = look(handle, "libvlc_release", as: (@convention(c) (Instance) -> Void).self),
            let version = look(handle, "libvlc_get_version", as: Text.self),
            let errorText = look(handle, "libvlc_errmsg", as: Text.self),
            let logSet = look(
                handle, "libvlc_log_set",
                as: (@convention(c) (Instance, LogCallback, UnsafeMutableRawPointer?) -> Void).self),
            let logUnset = look(handle, "libvlc_log_unset", as: (@convention(c) (Instance) -> Void).self),
            let mediaNewPath = look(
                handle, "libvlc_media_new_path",
                as: (@convention(c) (Instance, UnsafePointer<CChar>) -> Media?).self),
            let mediaAddOption = look(
                handle, "libvlc_media_add_option",
                as: (@convention(c) (Media, UnsafePointer<CChar>) -> Void).self),
            let mediaRelease = look(handle, "libvlc_media_release", as: (@convention(c) (Media) -> Void).self),
            let playerNew = look(
                handle, "libvlc_media_player_new_from_media", as: (@convention(c) (Media) -> Player?).self),
            let playerRelease = look(handle, "libvlc_media_player_release", as: OfPlayer.self),
            let setNsobject = look(
                handle, "libvlc_media_player_set_nsobject",
                as: (@convention(c) (Player, UnsafeMutableRawPointer?) -> Void).self),
            let play = look(handle, "libvlc_media_player_play", as: (@convention(c) (Player) -> Int32).self),
            let stop = look(handle, "libvlc_media_player_stop", as: OfPlayer.self),
            let state = look(handle, "libvlc_media_player_get_state", as: (@convention(c) (Player) -> Int32).self),
            let time = look(handle, "libvlc_media_player_get_time", as: (@convention(c) (Player) -> Int64).self),
            let hasVout = look(handle, "libvlc_media_player_has_vout", as: (@convention(c) (Player) -> UInt32).self),
            let eventManager = look(
                handle, "libvlc_media_player_event_manager",
                as: (@convention(c) (Player) -> OpaquePointer?).self),
            let eventAttach = look(
                handle, "libvlc_event_attach",
                as: (@convention(c) (OpaquePointer, Int32, EventCallback, UnsafeMutableRawPointer?) -> Int32).self),
            let setVolume = look(
                handle, "libvlc_audio_set_volume", as: (@convention(c) (Player, Int32) -> Int32).self),
            let getVolume = look(handle, "libvlc_audio_get_volume", as: (@convention(c) (Player) -> Int32).self)
        else {
            return nil
        }
        self.new = new
        self.release = release
        self.version = version
        self.errorText = errorText
        self.logSet = logSet
        self.logUnset = logUnset
        self.mediaNewPath = mediaNewPath
        self.mediaAddOption = mediaAddOption
        self.mediaRelease = mediaRelease
        self.playerNew = playerNew
        self.playerRelease = playerRelease
        self.setNsobject = setNsobject
        self.play = play
        self.stop = stop
        self.state = state
        self.time = time
        self.hasVout = hasVout
        self.eventManager = eventManager
        self.eventAttach = eventAttach
        self.setVolume = setVolume
        self.getVolume = getVolume
    }

    // One instance and the seconds it took: the plugin scan happens here.
    func instance() -> (Instance?, Double) {
        var strings: [UnsafePointer<CChar>?] = instanceOptions.map { UnsafePointer(strdup($0)) }
        let start = ProcessInfo.processInfo.systemUptime
        let made = strings.withUnsafeMutableBufferPointer { buffer in
            new(Int32(buffer.count), UnsafePointer(buffer.baseAddress))
        }
        let seconds = ProcessInfo.processInfo.systemUptime - start
        for string in strings {
            free(UnsafeMutableRawPointer(mutating: string))
        }
        strings.removeAll()
        return (made, rounded(seconds))
    }

    var lastError: String {
        return errorText().map { String(cString: $0) } ?? "no reason given"
    }
}

// MARK: - Event loop, application, windows, pictures

// Serves AppKit events for the given time: libVLC's video output hands work to the main thread.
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

func rounded(_ value: Double) -> Double {
    return (value * 100).rounded() / 100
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

// One screencapture of the main display under its own time limit: a dialog nobody can click must not hang the check.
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
    if !pumpUntil(12, { !process.isRunning }) {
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
func pictureWord(_ image: CGImage?, _ report: Report, key: String) -> String {
    guard let image = image else {
        return "none"
    }
    let left = pixel(image, 0.25, 0.4)
    let right = pixel(image, 0.75, 0.4)
    report.set(key + "_left", orNull(left))
    report.set(key + "_right", orNull(right))
    report.set(key + "_size", "\(image.width)x\(image.height)")
    return near(left, [1, 0, 0]) && near(right, [0, 0, 1]) ? "held" : "black"
}

func savePicture(_ image: CGImage?, _ name: String) {
    guard let image = image,
        let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
    else {
        return
    }
    FileManager.default.createFile(atPath: name, contents: data)
}

// MARK: - The checks

// Which OpenGL this process has: the image's own, or the software fallback of the inserted library.
func glWord() -> String {
    guard let library = ProcessInfo.processInfo.environment["ROUND_C_GL"] else {
        return "as-is"
    }
    return dlopen(library, RTLD_NOLOAD) != nil ? "software-interposed" : "interpose-missing"
}

struct Playing {
    let vlc: Vlc
    let instance: Instance
    let player: Player
    let window: NSWindow
    let view: NSView
}

// Loads the library out of the folder, plays the file into a desktop window and waits for the Playing event.
@MainActor
func startPlaying(_ report: Report, folder: String, file: String) -> Playing? {
    if !FileManager.default.fileExists(atPath: file) {
        report.set("error", "no file")
        return nil
    }
    setenv("VLC_PLUGIN_PATH", folder + "/plugins", 1)
    report.set("plugins_dat", FileManager.default.fileExists(atPath: folder + "/plugins/plugins.dat"))
    startApplication()
    guard let handle = dlopen(folder + "/libvlc.dylib", RTLD_NOW | RTLD_GLOBAL) else {
        report.set("error", dlerror().map { String(cString: $0) } ?? "dlopen failed")
        return nil
    }
    guard let vlc = Vlc(handle) else {
        report.set("error", "a libvlc symbol is missing")
        return nil
    }
    report.set("version", vlc.version().map { String(cString: $0) } ?? "none")
    let (made, seconds) = vlc.instance()
    report.set("new_seconds", seconds)
    guard let instance = made else {
        report.set("error", "libvlc_new: \(vlc.lastError)")
        return nil
    }
    Log.context = look(handle, "libvlc_log_get_context", as: LogContext.self)
    vlc.logSet(instance, onLog, nil)
    guard let media = vlc.mediaNewPath(instance, file) else {
        report.set("error", "libvlc_media_new_path: \(vlc.lastError)")
        return nil
    }
    for option in mediaOptions {
        vlc.mediaAddOption(media, option)
    }
    let madePlayer = vlc.playerNew(media)
    vlc.mediaRelease(media)
    guard let player = madePlayer else {
        report.set("error", "libvlc_media_player_new_from_media: \(vlc.lastError)")
        return nil
    }
    if let manager = vlc.eventManager(player) {
        report.set("event_attached", vlc.eventAttach(manager, eventPlaying, onEvent, nil) == 0)
    }
    let window = desktopWindow(NSRect(x: 100, y: 100, width: 640, height: 360))
    guard let view = window.contentView else {
        report.set("error", "no view")
        return nil
    }
    vlc.setNsobject(player, Unmanaged.passUnretained(view).toOpaque())
    window.orderFrontRegardless()
    let start = ProcessInfo.processInfo.systemUptime
    report.set("play", Int(vlc.play(player)))
    let playing = pumpUntil(20, { Shared.collected.playingAt != nil })
    report.set("playing", playing)
    if let at = Shared.collected.playingAt {
        report.set("playing_seconds", rounded(at - start))
    }
    report.set("state_playing", vlc.state(player) == statePlaying)
    return Playing(vlc: vlc, instance: instance, player: player, window: window, view: view)
}

func reportLog(_ report: Report) {
    let log = Shared.collected.snapshot
    report.set("modules", log.modules)
    report.set("log_errors", log.errors)
    for (key, job) in [("vout", "vout display"), ("aout", "audio output")] {
        let line = log.modules.last { $0.hasPrefix("using \(job) module ") }
        let name = line?.split(separator: "\"").dropFirst().first.map { String($0) }
        report.word(key, name ?? "none")
    }
}

@MainActor
func checkPlay(_ report: Report, folder: String, file: String) {
    report.word("draws", "no")
    report.word("thread", "unknown")
    let name = (file as NSString).lastPathComponent
    report.set("file", name)
    guard let playing = startPlaying(report, folder: folder, file: file) else {
        reportLog(report)
        return
    }
    let vlc = playing.vlc
    pump(4)
    report.set("has_vout", Int(vlc.hasVout(playing.player)))
    report.set("time_ms", Int(vlc.time(playing.player)))
    report.set("subviews", playing.view.subviews.map { String(describing: type(of: $0)) })

    let own = ownWindowImage(playing.window.windowNumber)
    let capture = pictureWord(own, report, key: "own")
    savePicture(own, "vlc-own-\(name)-\(glWord()).png")
    report.word("capture", capture)
    var cut: CGImage?
    if let display = screencapture("vlc-screen-\(name)-\(glWord()).png"), let screen = NSScreen.screens.first?.frame {
        let scale = Double(display.width) / Double(screen.width)
        let frame = playing.window.frame
        cut = display.cropping(
            to: CGRect(
                x: Double(frame.minX - screen.minX) * scale, y: Double(screen.maxY - frame.maxY) * scale,
                width: Double(frame.width) * scale, height: Double(frame.height) * scale))
    }
    let shown = pictureWord(cut, report, key: "screen")
    report.word("screen", shown)
    report.word("draws", capture == "held" || shown == "held" ? "yes" : "no")

    report.set("set_volume", Int(vlc.setVolume(playing.player, 30)))
    pump(1)
    report.set("volume", Int(vlc.getVolume(playing.player)))

    var found: [String: Bool] = [:]
    let core = dlopen(folder + "/libvlccore.dylib", RTLD_NOW)
    for symbol in coreSymbols {
        found[symbol] = core != nil && dlsym(core, symbol) != nil
    }
    report.set("core_symbols", found)
    reportLog(report)

    // Stop on a second thread while the main loop runs. A stop without a picture on screen proves nothing.
    let drawn = Shared.collected.playingAt != nil && vlc.hasVout(playing.player) > 0
    report.set("drawn_before_stop", drawn)
    let stopped = Box()
    report.word("thread", "hang")
    let start = ProcessInfo.processInfo.systemUptime
    Thread.detachNewThread {
        vlc.stop(playing.player)
        stopped.done = true
    }
    if !pumpUntil(10, { stopped.done }) {
        return
    }
    report.set("thread_stop_seconds", rounded(ProcessInfo.processInfo.systemUptime - start))
    report.word("thread", drawn ? "ok" : "unknown")
    vlc.playerRelease(playing.player)
    vlc.logUnset(playing.instance)
    vlc.release(playing.instance)
    playing.window.orderOut(nil)
    playing.window.close()
    // The second start of the library in one process.
    let (again, seconds) = vlc.instance()
    report.set("new_again_seconds", seconds)
    if let again = again {
        vlc.release(again)
    }
}

@MainActor
func checkStopMain(_ report: Report, folder: String, file: String) {
    report.word("main", "unknown")
    guard let playing = startPlaying(report, folder: folder, file: file) else {
        reportLog(report)
        return
    }
    pump(2)
    reportLog(report)
    let drawn = Shared.collected.playingAt != nil && playing.vlc.hasVout(playing.player) > 0
    report.set("drawn_before_stop", drawn)
    let stopped = Box()
    report.word("main", "hang")
    // The main thread cannot watch itself: after the limit this thread ends the process with what is known.
    Thread.detachNewThread {
        Thread.sleep(forTimeInterval: 10)
        if stopped.done {
            return
        }
        note("libvlc_media_player_stop on the main thread did not return in 10 s")
        report.emit(ok: true)
        _exit(0)
    }
    let start = ProcessInfo.processInfo.systemUptime
    playing.vlc.stop(playing.player)
    stopped.done = true
    report.set("main_stop_seconds", rounded(ProcessInfo.processInfo.systemUptime - start))
    report.word("main", drawn ? "ok" : "unknown")
    playing.window.orderOut(nil)
    playing.window.close()
}

// MARK: - Main

@MainActor
func runCheck(_ arguments: [String]) -> Int32 {
    let usage = "usage: round-c-vlc play|stop-main <folder> <file>"
    if arguments.count < 4 {
        note(usage)
        return 2
    }
    let name = arguments[1]
    let folder = arguments[2]
    let file = arguments[3]
    let report = Report(check: name)
    report.word("gl", glWord())
    switch name {
    case "play":
        startWatchdog(report, seconds: 75)
        checkPlay(report, folder: folder, file: file)
    case "stop-main":
        startWatchdog(report, seconds: 45)
        checkStopMain(report, folder: folder, file: file)
    default:
        note(usage)
        return 2
    }
    report.emit(ok: true)
    return 0
}

// Only this program gets the library: a DYLD_ variable set in the shell would reach every program of the step.
if let library = ProcessInfo.processInfo.environment["ROUND_C_GL"] {
    if getenv("DYLD_INSERT_LIBRARIES") == nil {
        setenv("DYLD_INSERT_LIBRARIES", library, 1)
        var words: [UnsafeMutablePointer<CChar>?] = CommandLine.arguments.map { strdup($0) }
        words.append(nil)
        execv(CommandLine.arguments[0], &words)
        note("the program could not start itself again, errno \(errno)")
    }
    unsetenv("DYLD_INSERT_LIBRARIES")
}

let status = MainActor.assumeIsolated { runCheck(CommandLine.arguments) }
// The player of a hanging stop must not be torn down by the exit handlers.
_exit(status)
