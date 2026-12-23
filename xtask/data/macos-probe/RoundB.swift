// RoundB.swift: the throwaway desktop probe of Round B (plan 06-09, 06-CONTEXT D-49 and D-52).
//
// It answers, on the GitHub-hosted macOS images, what the design of Round B depends on. It is not product code, it is
// not built by Cargo and it is not a flag of any Sucrose binary. Only .github/workflows/macos-probe.yml compiles it
// (swiftc) and runs it: one process per check, each under a time limit.
//
//     round-b virtual-display|span|fullscreen|capture|notifications|desktop-picture|finder
//
// Output: exactly one JSON object on stdout for a check (keys "check", "ok" and the facts it could read), and notes on
// stderr, so that a check that is killed still shows how far it got. The pictures go into the working directory. A
// check never waits for input. "ok" says that the check ran to its end, not that the answer is yes.
//
// The private classes CGVirtualDisplayDescriptor, CGVirtualDisplay, CGVirtualDisplaySettings and CGVirtualDisplayMode
// are used here to make a second display (D-52 item 5: only in the probe and in test helpers, never in the app). They
// are looked up at run time, so the file compiles with the public SDK.

import AppKit
import CoreGraphics
import Foundation
import OpenGL
import OpenGL.GL3
import QuartzCore

typealias JSON = [String: Any]
// What a message that gives back an object returns.
typealias ObjectPointer = UnsafeMutableRawPointer?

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

// MARK: - The report, the cleanup and the watchdog

final class Report: @unchecked Sendable {
    private let lock = NSLock()
    private var facts: JSON
    private var printed = false

    init(check: String) {
        facts = ["check": check]
    }

    func set(_ key: String, _ value: Any) {
        lock.lock()
        defer { lock.unlock() }
        facts[key] = value
        note("\(key) = \(value)")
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
        var line = Data("{\"check\":\"unserialisable\",\"ok\":false}".utf8)
        if JSONSerialization.isValidJSONObject(facts),
            let data = try? JSONSerialization.data(withJSONObject: facts, options: [.sortedKeys])
        {
            line = data
        }
        line.append(contentsOf: [10])
        FileHandle.standardOutput.write(line)
    }
}

// What has to be put back whether the check ends or runs into its time limit. Runs once, newest first.
final class Cleanup: @unchecked Sendable {
    private let lock = NSLock()
    private var actions: [() -> Void] = []

    func add(_ action: @escaping () -> Void) {
        lock.lock()
        defer { lock.unlock() }
        actions.append(action)
    }

    func run() {
        lock.lock()
        let pending = actions
        actions = []
        lock.unlock()
        for action in pending.reversed() {
            action()
        }
    }
}

func startWatchdog(_ report: Report, _ cleanup: Cleanup, seconds: Double) {
    Thread.detachNewThread {
        Thread.sleep(forTimeInterval: seconds)
        note("watchdog: the check did not finish in \(seconds) s")
        report.set("watchdog", true)
        // The restores run on the main thread when it still serves its run loop.
        DispatchQueue.main.async { cleanup.run() }
        Thread.sleep(forTimeInterval: 6)
        report.emit(ok: false)
        _exit(3)
    }
}

// MARK: - Event loop, application, screens

// Serves AppKit events for the given time, so windows are drawn and notifications arrive.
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
func startApplication(_ policy: NSApplication.ActivationPolicy) -> NSApplication {
    let app = NSApplication.shared
    app.setActivationPolicy(policy)
    app.finishLaunching()
    pump(0.5)
    return app
}

func rectValue(_ rect: CGRect) -> JSON {
    return [
        "x": Double(rect.origin.x),
        "y": Double(rect.origin.y),
        "width": Double(rect.size.width),
        "height": Double(rect.size.height),
    ]
}

@MainActor
func displayID(of screen: NSScreen) -> CGDirectDisplayID {
    let number = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber
    return number?.uint32Value ?? 0
}

@MainActor
func screen(with id: CGDirectDisplayID) -> NSScreen? {
    return NSScreen.screens.first { displayID(of: $0) == id }
}

@MainActor
func screenFacts() -> [JSON] {
    return NSScreen.screens.map { screen -> JSON in
        let id = displayID(of: screen)
        let insets = screen.safeAreaInsets
        return [
            "display_id": Int(id),
            "main": id == CGMainDisplayID(),
            "frame": rectValue(screen.frame),
            "cg_bounds": rectValue(CGDisplayBounds(id)),
            "visible_frame": rectValue(screen.visibleFrame),
            "backing_scale": Double(screen.backingScaleFactor),
            "safe_area_top": Double(insets.top),
        ]
    }
}

// MARK: - Window list, pictures

// What is on screen, front to back: the owner's pid, the layer, the bounds and the alpha, which need no permission. No
// title of a window is read (T-02-28). "bundle" is the identifier of the application the pid belongs to.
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
            "pid": pid,
            "bundle": orNull(NSRunningApplication(processIdentifier: pid_t(pid))?.bundleIdentifier),
            "layer": (info[kCGWindowLayer as String] as? Int) ?? 0,
            "bounds": rectValue(bounds),
            "alpha": (info[kCGWindowAlpha as String] as? Double) ?? 0,
        ]
    }
}

func listedBounds(_ entry: JSON) -> CGRect {
    let bounds = (entry["bounds"] as? JSON) ?? [:]
    return CGRect(
        x: (bounds["x"] as? Double) ?? 0, y: (bounds["y"] as? Double) ?? 0,
        width: (bounds["width"] as? Double) ?? 0, height: (bounds["height"] as? Double) ?? 0)
}

// The menu bar window has layer 24 (kCGMainMenuWindowLevel).
func menuBarOnScreen(_ list: [JSON]) -> Bool {
    let main = CGDisplayBounds(CGMainDisplayID())
    return list.contains { ($0["layer"] as? Int) == 24 && listedBounds($0).intersects(main) }
}

// CGWindowListCreateImage is not in the macOS 15 SDK any more, so it is looked up at run time.
func windowImage(_ bounds: CGRect, _ listOption: UInt32, _ window: UInt32, _ imageOption: UInt32) -> CGImage? {
    typealias Create = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> UnsafeMutableRawPointer?
    guard let symbol = lookUp("CGWindowListCreateImage") else {
        return nil
    }
    let create = unsafeBitCast(symbol, to: Create.self)
    guard let pointer = create(bounds, listOption, window, imageOption) else {
        return nil
    }
    return Unmanaged<CGImage>.fromOpaque(pointer).takeRetainedValue()
}

func lookUp(_ name: String) -> UnsafeMutableRawPointer? {
    // RTLD_DEFAULT is the pointer -2; Swift does not import the macro.
    return dlsym(UnsafeMutableRawPointer(bitPattern: -2), name)
}

// The sRGB value (0...1) of the pixel in the middle of an image.
func centre(of image: CGImage) -> [Double]? {
    let middle = CGRect(x: image.width / 2, y: image.height / 2, width: 1, height: 1)
    guard let single = image.cropping(to: middle), let space = CGColorSpace(name: CGColorSpace.sRGB) else {
        return nil
    }
    // Drawing into an sRGB context converts from the display's colour profile.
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

func matches(_ read: [Double]?, _ expected: [Double]) -> Bool {
    guard let read = read else {
        return false
    }
    return zip(read, expected).allSatisfy { abs($0 - $1) <= 0.25 }
}

struct Picture {
    let status: String
    let rgb: [Double]?
}

// One screencapture of one display under its own watchdog: a consent dialog nobody can click must not hang the check.
@MainActor
func screencapture(display number: Int, to path: String) -> Picture {
    try? FileManager.default.removeItem(atPath: path)
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    process.arguments = ["-x", "-D", String(number), path]
    do {
        try process.run()
    } catch {
        note("screencapture did not start: \(error)")
        return Picture(status: "error", rgb: nil)
    }
    let deadline = Date(timeIntervalSinceNow: 12)
    while process.isRunning && Date() < deadline {
        pump(0.1)
    }
    if process.isRunning {
        kill(process.processIdentifier, SIGKILL)
        process.waitUntilExit()
        try? FileManager.default.removeItem(atPath: path)
        return Picture(status: "timeout", rgb: nil)
    }
    process.waitUntilExit()
    guard let data = FileManager.default.contents(atPath: path),
        let image = NSBitmapImageRep(data: data)?.cgImage
    else {
        return Picture(status: "no picture, exit \(process.terminationStatus)", rgb: nil)
    }
    return Picture(status: "ok", rgb: centre(of: image))
}

// MARK: - The virtual display (private classes of CoreGraphics)

func messageSend<Function>(_ type: Function.Type) -> Function? {
    guard let symbol = lookUp("objc_msgSend") else {
        return nil
    }
    return unsafeBitCast(symbol, to: type)
}

// "+alloc" and an initializer are sent with the initializer's own signature: it consumes the reference "+alloc" gave
// and returns one, which "owned" takes over.
func allocate(_ type: AnyClass) -> UnsafeMutableRawPointer? {
    typealias Alloc = @convention(c) (UnsafeMutableRawPointer, Selector) -> UnsafeMutableRawPointer?
    guard let send = messageSend(Alloc.self) else {
        return nil
    }
    return send(Unmanaged.passUnretained(type as AnyObject).toOpaque(), NSSelectorFromString("alloc"))
}

func owned(_ pointer: UnsafeMutableRawPointer?) -> NSObject? {
    guard let pointer = pointer else {
        return nil
    }
    return Unmanaged<NSObject>.fromOpaque(pointer).takeRetainedValue()
}

func typeEncoding(_ type: AnyClass, _ selector: String) -> Any {
    guard let method = class_getInstanceMethod(type, NSSelectorFromString(selector)),
        let encoding = method_getTypeEncoding(method)
    else {
        return NSNull()
    }
    return String(cString: encoding)
}

func setIfPossible(_ object: NSObject, _ key: String, _ value: Any, _ missing: inout [String]) {
    let setter = "set" + key.prefix(1).uppercased() + String(key.dropFirst()) + ":"
    if object.responds(to: NSSelectorFromString(setter)) {
        object.setValue(value, forKey: key)
    } else {
        missing.append(key)
    }
}

func makeMode(_ type: AnyClass, width: Int, height: Int) -> NSObject? {
    typealias Initialise = @convention(c) (UnsafeMutableRawPointer, Selector, UInt32, UInt32, Double) -> ObjectPointer
    let selector = NSSelectorFromString("initWithWidth:height:refreshRate:")
    guard class_respondsToSelector(type, selector), let send = messageSend(Initialise.self), let raw = allocate(type)
    else {
        return nil
    }
    return owned(send(raw, selector, UInt32(width), UInt32(height), 60))
}

final class VirtualDisplay {
    let id: CGDirectDisplayID
    private var display: NSObject?

    init(display: NSObject, id: CGDirectDisplayID) {
        self.display = display
        self.id = id
    }

    // The display goes away when its last reference does.
    func remove() {
        autoreleasepool {
            display = nil
        }
    }
}

// A display of "width" x "height" points, at a backing scale of 2 when "hiDPI" asks for it and the mode is offered.
// "modes" are the pixel or point sizes handed to the settings. What happened goes into "facts".
func makeVirtualDisplay(width: Int, height: Int, hiDPI: Bool, modes: [(Int, Int)], facts: inout JSON)
    -> VirtualDisplay?
{
    let names = [
        "CGVirtualDisplayDescriptor", "CGVirtualDisplay", "CGVirtualDisplaySettings", "CGVirtualDisplayMode",
    ]
    var found: JSON = [:]
    for name in names {
        found[name] = NSClassFromString(name) != nil
    }
    facts["classes"] = found
    guard let descriptorClass = NSClassFromString("CGVirtualDisplayDescriptor") as? NSObject.Type,
        let displayClass = NSClassFromString("CGVirtualDisplay"),
        let settingsClass = NSClassFromString("CGVirtualDisplaySettings") as? NSObject.Type,
        let modeClass = NSClassFromString("CGVirtualDisplayMode")
    else {
        return nil
    }
    facts["mode_init_encoding"] = typeEncoding(modeClass, "initWithWidth:height:refreshRate:")

    return autoreleasepool { () -> VirtualDisplay? in
        var missing: [String] = []
        let factor = hiDPI ? 2 : 1
        let descriptor = descriptorClass.init()
        if descriptor.responds(to: NSSelectorFromString("setDispatchQueue:")) {
            _ = descriptor.perform(NSSelectorFromString("setDispatchQueue:"), with: DispatchQueue.main)
        } else {
            setIfPossible(descriptor, "queue", DispatchQueue.main, &missing)
        }
        setIfPossible(descriptor, "name", "Sucrose probe", &missing)
        setIfPossible(descriptor, "maxPixelsWide", NSNumber(value: UInt32(width * factor)), &missing)
        setIfPossible(descriptor, "maxPixelsHigh", NSNumber(value: UInt32(height * factor)), &missing)
        setIfPossible(descriptor, "sizeInMillimeters", NSValue(size: NSSize(width: 600, height: 340)), &missing)
        setIfPossible(descriptor, "vendorID", NSNumber(value: UInt32(0x5355)), &missing)
        setIfPossible(descriptor, "productID", NSNumber(value: UInt32(hiDPI ? 2 : 1)), &missing)
        setIfPossible(descriptor, "serialNum", NSNumber(value: UInt32(1)), &missing)

        typealias Initialise = @convention(c) (UnsafeMutableRawPointer, Selector, UnsafeMutableRawPointer) -> ObjectPointer
        let initialise = NSSelectorFromString("initWithDescriptor:")
        guard class_respondsToSelector(displayClass, initialise), let send = messageSend(Initialise.self),
            let raw = allocate(displayClass),
            let display = owned(send(raw, initialise, Unmanaged.passUnretained(descriptor).toOpaque()))
        else {
            facts["missing_keys"] = missing
            facts["created"] = false
            return nil
        }
        facts["created"] = true

        let settings = settingsClass.init()
        let offered = modes.compactMap { makeMode(modeClass, width: $0.0, height: $0.1) }
        setIfPossible(settings, "modes", offered, &missing)
        setIfPossible(settings, "hiDPI", NSNumber(value: UInt32(hiDPI ? 1 : 0)), &missing)
        facts["missing_keys"] = missing

        typealias Apply = @convention(c) (UnsafeMutableRawPointer, Selector, UnsafeMutableRawPointer) -> ObjCBool
        let apply = NSSelectorFromString("applySettings:")
        guard display.responds(to: apply), let sendApply = messageSend(Apply.self) else {
            facts["applied"] = false
            return nil
        }
        let applied = sendApply(
            Unmanaged.passUnretained(display).toOpaque(), apply, Unmanaged.passUnretained(settings).toOpaque())
        facts["applied"] = applied.boolValue
        let id = (display.value(forKey: "displayID") as? NSNumber)?.uint32Value ?? 0
        facts["display_id"] = Int(id)
        return VirtualDisplay(display: display, id: id)
    }
}

// Puts a display at "origin" (CoreGraphics points) and takes it out of a mirror set, for the login session.
func arrange(_ id: CGDirectDisplayID, at origin: CGPoint) -> Bool {
    var configuration: CGDisplayConfigRef?
    if CGBeginDisplayConfiguration(&configuration) != .success {
        return false
    }
    if CGDisplayMirrorsDisplay(id) != 0 {
        // The null display: the mirrored display becomes one of its own.
        CGConfigureDisplayMirrorOfDisplay(configuration, id, CGDirectDisplayID(0))
    }
    CGConfigureDisplayOrigin(configuration, id, Int32(origin.x), Int32(origin.y))
    return CGCompleteDisplayConfiguration(configuration, .forSession) == .success
}

// Waits until the display is a screen of its own.
@MainActor
func waitForScreen(_ id: CGDirectDisplayID, facts: inout JSON) -> Bool {
    if pumpUntil(10, { screen(with: id) != nil }) {
        return true
    }
    if CGDisplayMirrorsDisplay(id) != 0 {
        let main = CGDisplayBounds(CGMainDisplayID())
        facts["unmirrored"] = arrange(id, at: CGPoint(x: main.maxX, y: 0))
        return pumpUntil(10, { screen(with: id) != nil })
    }
    return false
}

// Picks a mode of the display whose pixels are twice its points, when one is offered and the display is at 1x.
func switchToTwice(_ id: CGDirectDisplayID, width: Int, facts: inout JSON) -> Bool {
    let options = [kCGDisplayShowDuplicateLowResolutionModes as String: true] as CFDictionary
    let modes = (CGDisplayCopyAllDisplayModes(id, options) as? [CGDisplayMode]) ?? []
    facts["offered_modes"] = modes.map { "\($0.width)x\($0.height) pixels \($0.pixelWidth)x\($0.pixelHeight)" }
    guard let mode = modes.first(where: { $0.width == width && $0.pixelWidth == 2 * width }) else {
        return false
    }
    return CGDisplaySetDisplayMode(id, mode, nil) == .success
}

// MARK: - virtual-display

final class Counter: @unchecked Sendable {
    var value = 0
}

@MainActor
func checkVirtualDisplay(_ report: Report) {
    _ = startApplication(.accessory)
    let counter = Counter()
    let token = NotificationCenter.default.addObserver(
        forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: nil
    ) { _ in counter.value += 1 }
    defer { NotificationCenter.default.removeObserver(token) }

    let before = NSScreen.screens.count
    report.set("screens_before", screenFacts())
    var notifications: JSON = [:]
    var everyStepNotified = true
    var removedEvery = true
    var addedAny = false

    // The 2x display is tried with the mode given as points, and then with the pixels offered too.
    let attempts: [(name: String, hiDPI: Bool, modes: [(Int, Int)])] = [
        ("1x", false, [(1920, 1080)]),
        ("2x", true, [(1920, 1080)]),
        ("2x_pixels", true, [(3840, 2160), (1920, 1080)]),
    ]
    var scaleTwo = false
    var added: [String: Bool] = [:]
    for attempt in attempts {
        if attempt.name == "2x_pixels" && scaleTwo {
            continue
        }
        var facts: JSON = [:]
        counter.value = 0
        let made = makeVirtualDisplay(
            width: 1920, height: 1080, hiDPI: attempt.hiDPI, modes: attempt.modes, facts: &facts)
        guard let display = made else {
            report.set("attempt_\(attempt.name)", facts)
            added[attempt.name] = false
            continue
        }
        let appeared = waitForScreen(display.id, facts: &facts) && NSScreen.screens.count > before
        added[attempt.name] = appeared
        pump(1)
        notifications["add_\(attempt.name)"] = counter.value
        if let shown = screen(with: display.id) {
            addedAny = true
            facts["backing_scale"] = Double(shown.backingScaleFactor)
            facts["how_scale"] = "as made"
            if attempt.hiDPI && shown.backingScaleFactor < 2 {
                if switchToTwice(display.id, width: 1920, facts: &facts) {
                    pumpUntil(10, { screen(with: display.id)?.backingScaleFactor == 2 })
                    facts["backing_scale"] = Double(screen(with: display.id)?.backingScaleFactor ?? 0)
                    facts["how_scale"] = "after CGDisplaySetDisplayMode"
                }
            }
            if attempt.hiDPI && screen(with: display.id)?.backingScaleFactor == 2 {
                scaleTwo = true
            }
        }
        facts["screens"] = screenFacts()

        counter.value = 0
        display.remove()
        let removed = pumpUntil(10, { screen(with: display.id) == nil && NSScreen.screens.count == before })
        pump(1)
        facts["removed"] = removed
        notifications["remove_\(attempt.name)"] = counter.value
        if appeared {
            removedEvery = removedEvery && removed
            everyStepNotified = everyStepNotified && (notifications["add_\(attempt.name)"] as? Int ?? 0) > 0
                && counter.value > 0
        }
        report.set("attempt_\(attempt.name)", facts)
    }

    report.set("added_1x", added["1x"] ?? false)
    report.set("added_2x", (added["2x"] ?? false) || (added["2x_pixels"] ?? false))
    report.set("scale_2x", scaleTwo)
    report.set("removed", addedAny && removedEvery)
    report.set("notifications", notifications)
    report.set("notified_every_step", addedAny && everyStepNotified)
}

// MARK: - Windows of the span check

let openGLAttributes: [NSOpenGLPixelFormatAttribute] = [
    NSOpenGLPixelFormatAttribute(NSOpenGLPFAOpenGLProfile),
    NSOpenGLPixelFormatAttribute(NSOpenGLProfileVersion3_2Core),
    NSOpenGLPixelFormatAttribute(NSOpenGLPFADoubleBuffer),
    // There is no accelerated OpenGL on the hosted images (06-PROBE.md), so the software renderer is asked for.
    NSOpenGLPixelFormatAttribute(NSOpenGLPFARendererID),
    NSOpenGLPixelFormatAttribute(kCGLRendererGenericFloatID),
    0,
]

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

// Red on the left half and blue on the right half of the view.
@MainActor
func paintHalves(_ view: NSView) {
    view.wantsLayer = true
    let size = view.frame.size
    let colours = [CGColor(srgbRed: 1, green: 0, blue: 0, alpha: 1), CGColor(srgbRed: 0, green: 0, blue: 1, alpha: 1)]
    for (index, colour) in colours.enumerated() {
        let half = CALayer()
        half.frame = CGRect(x: CGFloat(index) * size.width / 2, y: 0, width: size.width / 2, height: size.height)
        half.backgroundColor = colour
        view.layer?.addSublayer(half)
    }
}

@MainActor
func clearHalves(_ context: NSOpenGLContext, width: Int, height: Int) {
    context.makeCurrentContext()
    context.update()
    glViewport(0, 0, GLsizei(width), GLsizei(height))
    glEnable(GLenum(GL_SCISSOR_TEST))
    // Twice, so that both buffers of the double buffered context hold the picture.
    for _ in 0..<2 {
        glScissor(0, 0, GLsizei(width / 2), GLsizei(height))
        glClearColor(1, 0, 0, 1)
        glClear(GLbitfield(GL_COLOR_BUFFER_BIT))
        glScissor(GLint(width / 2), 0, GLsizei(width - width / 2), GLsizei(height))
        glClearColor(0, 0, 1, 1)
        glClear(GLbitfield(GL_COLOR_BUFFER_BIT))
        context.flushBuffer()
        pump(0.2)
    }
    glDisable(GLenum(GL_SCISSOR_TEST))
}

@MainActor
func closeAll(_ windows: [NSWindow]) {
    for window in windows {
        window.orderOut(nil)
        window.close()
    }
    pump(1)
}

final class Captures {
    var timedOut = false
}

// Reads both displays: the main one is screencapture's display 1 and has to be red, the second has to be blue.
@MainActor
func readBoth(_ name: String, second: CGDirectDisplayID, captures: Captures) -> (verdict: String, facts: JSON) {
    var facts: JSON = [:]
    var verdicts: [Bool] = []
    var read = 0
    let expected: [(number: Int, id: CGDirectDisplayID, colour: [Double])] = [
        (1, CGMainDisplayID(), [1, 0, 0]), (2, second, [0, 0, 1]),
    ]
    for target in expected {
        var picture = Picture(status: "skipped after a timeout", rgb: nil)
        if !captures.timedOut {
            picture = screencapture(display: target.number, to: "\(name)-\(target.number).png")
            captures.timedOut = picture.status == "timeout"
        }
        // The same display composed by the window server, as a second witness.
        let composed = windowImage(CGDisplayBounds(target.id), 1, 0, 0).flatMap { centre(of: $0) }
        facts["d\(target.number)_status"] = picture.status
        facts["d\(target.number)_rgb"] = orNull(picture.rgb)
        facts["d\(target.number)_composed_rgb"] = orNull(composed)
        if let rgb = picture.rgb ?? composed {
            read += 1
            verdicts.append(matches(rgb, target.colour))
        }
    }
    let verdict = read < 2 ? "unknown" : (verdicts.allSatisfy { $0 } ? "yes" : "no")
    facts["shows_both"] = verdict
    return (verdict, facts)
}

@MainActor
func checkSpan(_ report: Report, _ cleanup: Cleanup) {
    _ = startApplication(.accessory)
    report.set("separate_spaces", NSScreen.screensHaveSeparateSpaces)
    guard let primary = NSScreen.screens.first else {
        report.set("error", "no screen")
        return
    }
    // As large as the main display, so that the halves of the union are exactly the two displays.
    let width = Int(primary.frame.width)
    let height = Int(primary.frame.height)
    var facts: JSON = [:]
    let made = makeVirtualDisplay(width: width, height: height, hiDPI: false, modes: [(width, height)], facts: &facts)
    guard let display = made, waitForScreen(display.id, facts: &facts) else {
        report.set("virtual_display", facts)
        report.set("error", "no second display")
        return
    }
    cleanup.add { display.remove() }
    let main = CGDisplayBounds(CGMainDisplayID())
    facts["arranged"] = arrange(display.id, at: CGPoint(x: main.maxX, y: 0))
    pumpUntil(5, { screen(with: display.id)?.frame.minX == primary.frame.maxX })
    pump(2)
    report.set("virtual_display", facts)
    report.set("screens", screenFacts())
    guard let first = screen(with: CGMainDisplayID()), let other = screen(with: display.id) else {
        report.set("error", "a screen is missing after arranging")
        return
    }
    let screens = [first, other]
    let union = first.frame.union(other.frame)
    report.set("union", rectValue(union))
    let captures = Captures()

    // One window over both displays.
    let single = desktopWindow(union)
    let painted = NSView(frame: NSRect(origin: .zero, size: union.size))
    single.contentView = painted
    paintHalves(painted)
    single.orderFrontRegardless()
    pump(2)
    var one = readBoth("span-one", second: display.id, captures: captures)
    one.facts["window_frame"] = rectValue(single.frame)
    one.facts["on_screen"] = onScreenWindows()
    report.set("one_window", one.verdict)
    report.set("one_window_facts", one.facts)
    closeAll([single])

    // One window per display, each with a view as large as the union, placed so that the display shows its own part.
    @MainActor
    func slices() -> (windows: [NSWindow], parts: [NSView]) {
        var windows: [NSWindow] = []
        var parts: [NSView] = []
        for screen in screens {
            let window = desktopWindow(screen.frame)
            let content = NSView(frame: NSRect(origin: .zero, size: screen.frame.size))
            content.wantsLayer = true
            content.layer?.masksToBounds = true
            let origin = NSPoint(x: union.minX - screen.frame.minX, y: union.minY - screen.frame.minY)
            let part = NSView(frame: NSRect(origin: origin, size: union.size))
            content.addSubview(part)
            window.contentView = content
            windows.append(window)
            parts.append(part)
        }
        return (windows, parts)
    }

    let layered = slices()
    for part in layered.parts {
        paintHalves(part)
    }
    for window in layered.windows {
        window.orderFrontRegardless()
    }
    pump(2)
    var layer = readBoth("span-layer", second: display.id, captures: captures)
    layer.facts["window_frames"] = layered.windows.map { rectValue($0.frame) }
    layer.facts["on_screen"] = onScreenWindows()
    report.set("slices_layer", layer.verdict)
    report.set("slices_layer_facts", layer.facts)
    closeAll(layered.windows)

    let drawn = slices()
    var contexts: [NSOpenGLContext] = []
    for (window, part) in zip(drawn.windows, drawn.parts) {
        part.wantsBestResolutionOpenGLSurface = false
        window.orderFrontRegardless()
        guard let format = NSOpenGLPixelFormat(attributes: openGLAttributes),
            let context = NSOpenGLContext(format: format, share: nil)
        else {
            report.set("slices_gl", "unknown")
            report.set("error", "no OpenGL context")
            closeAll(drawn.windows)
            return
        }
        context.view = part
        contexts.append(context)
    }
    pump(1)
    for context in contexts {
        clearHalves(context, width: Int(union.width), height: Int(union.height))
    }
    pump(2)
    var gl = readBoth("span-gl", second: display.id, captures: captures)
    gl.facts["window_frames"] = drawn.windows.map { rectValue($0.frame) }
    gl.facts["view_frames"] = drawn.parts.map { rectValue($0.frame) }
    gl.facts["gl_error"] = Int(glGetError())
    report.set("slices_gl", gl.verdict)
    report.set("slices_gl_facts", gl.facts)
    NSOpenGLContext.clearCurrentContext()
    for context in contexts {
        context.clearDrawable()
    }
    closeAll(drawn.windows)
}

// MARK: - fullscreen

// The child: one window of one kind, held until the parent ends it.
@MainActor
func runWindow(_ kind: String, statePath: String) {
    // It ends by itself should the parent be killed.
    Thread.detachNewThread {
        Thread.sleep(forTimeInterval: 45)
        _exit(0)
    }
    let app = startApplication(.regular)
    guard let screen = NSScreen.screens.first else {
        return
    }
    let style: NSWindow.StyleMask =
        kind == "borderless" ? [.borderless] : [.titled, .closable, .resizable, .miniaturizable]
    let frame =
        kind == "borderless"
        ? screen.frame
        : NSRect(x: screen.frame.minX + 100, y: screen.frame.minY + 100, width: 600, height: 400)
    let window = NSWindow(contentRect: frame, styleMask: style, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.backgroundColor = NSColor.green
    if kind == "native" {
        window.collectionBehavior = [.fullScreenPrimary]
    }
    if kind == "borderless" {
        window.setFrame(screen.frame, display: true)
        window.orderFrontRegardless()
    } else {
        window.makeKeyAndOrderFront(nil)
    }
    app.activate(ignoringOtherApps: true)
    pump(1)

    var entered = false
    if kind == "native" {
        let done = Counter()
        let token = NotificationCenter.default.addObserver(
            forName: NSWindow.didEnterFullScreenNotification, object: window, queue: nil
        ) { _ in done.value += 1 }
        window.toggleFullScreen(nil)
        entered = pumpUntil(12, { done.value > 0 })
        NotificationCenter.default.removeObserver(token)
    } else if kind == "zoomed" {
        window.zoom(nil)
        pump(1)
        if window.frame != screen.visibleFrame {
            window.setFrame(screen.visibleFrame, display: true)
        }
    }
    pump(1)
    let state: JSON = [
        "entered_fullscreen": entered,
        "frame": rectValue(window.frame),
        "active": app.isActive,
    ]
    if let data = try? JSONSerialization.data(withJSONObject: state, options: [.sortedKeys]) {
        try? data.write(to: URL(fileURLWithPath: statePath), options: .atomic)
    }
    pump(40)
}

@MainActor
func checkFullscreen(_ report: Report, _ cleanup: Cleanup) {
    // The parent must never come in front of its child.
    _ = startApplication(.prohibited)
    report.set("screens", screenFacts())
    pump(1)
    let idle = onScreenWindows()
    report.set("menu_bar_idle", menuBarOnScreen(idle))
    report.set("on_screen_idle", idle)
    report.set("frontmost_idle", orNull(NSWorkspace.shared.frontmostApplication?.bundleIdentifier))

    for kind in ["borderless", "native", "zoomed"] {
        let statePath = FileManager.default.currentDirectoryPath + "/child-\(kind).state"
        try? FileManager.default.removeItem(atPath: statePath)
        let child = Process()
        child.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
        child.arguments = ["window", kind, statePath]
        child.standardOutput = FileHandle.standardError
        do {
            try child.run()
        } catch {
            report.set(kind, ["error": "the child did not start: \(error)"])
            continue
        }
        cleanup.add { child.terminate() }
        let ready = pumpUntil(20, { FileManager.default.fileExists(atPath: statePath) })
        pump(2)
        var facts: JSON = ["ready": ready]
        var entered = false
        if let data = FileManager.default.contents(atPath: statePath),
            let state = (try? JSONSerialization.jsonObject(with: data)) as? JSON
        {
            facts["child"] = state
            entered = (state["entered_fullscreen"] as? Bool) ?? false
        }
        let pid = Int(child.processIdentifier)
        let frontmost = NSWorkspace.shared.frontmostApplication
        facts["child_pid"] = pid
        facts["frontmost_pid"] = Int(frontmost?.processIdentifier ?? 0)
        facts["frontmost_is_child"] = Int(frontmost?.processIdentifier ?? 0) == pid
        let list = onScreenWindows()
        let own = list.filter { ($0["pid"] as? Int) == pid }
        let display = CGDisplayBounds(CGMainDisplayID())
        let covers = own.contains { ($0["layer"] as? Int) == 0 && listedBounds($0) == display }
        facts["display_bounds"] = rectValue(display)
        facts["on_screen"] = list
        facts["child_windows"] = own
        facts["covers_display"] = covers
        facts["menu_bar_on_screen"] = menuBarOnScreen(list)
        facts["safe_area_top"] = Double(NSScreen.screens.first?.safeAreaInsets.top ?? 0)
        report.set(kind, facts)
        if kind == "native" {
            report.set("native_verdict", !ready || !entered ? "not-reached" : (covers ? "covers" : "inset"))
        }
        child.terminate()
        child.waitUntilExit()
        pump(3)
    }
}

// MARK: - capture

@MainActor
func pictureWord(_ image: CGImage?, expected: [Double], facts: inout JSON, key: String) -> String {
    guard let image = image else {
        return "none"
    }
    let read = centre(of: image)
    facts["\(key)_size"] = "\(image.width)x\(image.height)"
    facts["\(key)_rgb"] = orNull(read)
    if matches(read, expected) {
        return "picture"
    }
    if let read = read, read.allSatisfy({ $0 < 0.1 }) {
        return "black"
    }
    return "other"
}

@MainActor
func checkCapture(_ report: Report) {
    _ = startApplication(.accessory)
    report.set("preflight_screen_capture", CGPreflightScreenCaptureAccess())
    report.set("symbol_found", lookUp("CGWindowListCreateImage") != nil)
    guard let primary = NSScreen.screens.first else {
        report.set("error", "no screen")
        return
    }
    let frame = NSRect(x: primary.frame.minX + 100, y: primary.frame.minY + 100, width: 400, height: 300)
    var facts: JSON = [:]
    // kCGWindowListOptionIncludingWindow (1 << 3) with kCGWindowImageBoundsIgnoreFraming (1 << 0).
    @MainActor
    func own(_ window: NSWindow) -> CGImage? {
        return windowImage(CGRect.null, 8, UInt32(window.windowNumber), 1)
    }

    let layered = desktopWindow(frame)
    let view = NSView(frame: NSRect(origin: .zero, size: frame.size))
    view.wantsLayer = true
    layered.contentView = view
    view.layer?.backgroundColor = CGColor(srgbRed: 0, green: 1, blue: 0, alpha: 1)
    layered.orderFrontRegardless()
    pump(2)
    report.set("layer", pictureWord(own(layered), expected: [0, 1, 0], facts: &facts, key: "layer"))
    closeAll([layered])

    let drawn = desktopWindow(frame)
    let surface = NSView(frame: NSRect(origin: .zero, size: frame.size))
    drawn.contentView = surface
    surface.wantsBestResolutionOpenGLSurface = false
    drawn.orderFrontRegardless()
    guard let format = NSOpenGLPixelFormat(attributes: openGLAttributes),
        let context = NSOpenGLContext(format: format, share: nil)
    else {
        report.set("gl", "unknown")
        report.set("facts", facts)
        return
    }
    context.view = surface
    pump(1)
    context.makeCurrentContext()
    context.update()
    glViewport(0, 0, GLsizei(frame.width), GLsizei(frame.height))
    for _ in 0..<2 {
        glClearColor(0, 1, 0, 1)
        glClear(GLbitfield(GL_COLOR_BUFFER_BIT))
        context.flushBuffer()
        pump(0.2)
    }
    pump(2)
    report.set("gl", pictureWord(own(drawn), expected: [0, 1, 0], facts: &facts, key: "gl"))
    report.set("facts", facts)
    NSOpenGLContext.clearCurrentContext()
    context.clearDrawable()
    closeAll([drawn])
}

// MARK: - notifications

final class Listener: NSObject {
    let way: String
    var names: [String] = []

    init(way: String) {
        self.way = way
    }

    @objc func received(_ notification: Notification) {
        names.append(notification.name.rawValue)
        note("notification (\(way)): \(notification.name.rawValue)")
    }
}

// Runs a program and gives back its exit status and standard output.
func command(_ path: String, _ arguments: [String]) -> (status: Int, output: String) {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: path)
    process.arguments = arguments
    let pipe = Pipe()
    process.standardOutput = pipe
    do {
        try process.run()
    } catch {
        return (-1, "\(error)")
    }
    let data = pipe.fileHandleForReading.readDataToEndOfFile()
    process.waitUntilExit()
    return (Int(process.terminationStatus), String(decoding: data, as: UTF8.self))
}

@MainActor
func checkNotifications(_ report: Report) {
    _ = startApplication(.accessory)
    // Distributed notifications are asked for in two ways: AppKit holds them back from an application that is not the
    // active one unless the observer says to deliver at once.
    let immediately = Listener(way: "deliver immediately")
    let coalescing = Listener(way: "default")
    let workspace = Listener(way: "workspace")
    let distributed = [
        "com.apple.screensaver.didstart", "com.apple.screensaver.didstop", "com.apple.screenIsLocked",
        "com.apple.screenIsUnlocked",
    ]
    let center = DistributedNotificationCenter.default()
    for name in distributed {
        center.addObserver(
            immediately, selector: #selector(Listener.received(_:)), name: Notification.Name(name), object: nil,
            suspensionBehavior: .deliverImmediately)
        center.addObserver(
            coalescing, selector: #selector(Listener.received(_:)), name: Notification.Name(name), object: nil,
            suspensionBehavior: .coalesce)
    }
    let names: [Notification.Name] = [
        NSWorkspace.willSleepNotification, NSWorkspace.didWakeNotification,
        NSWorkspace.screensDidSleepNotification, NSWorkspace.screensDidWakeNotification,
        NSWorkspace.sessionDidBecomeActiveNotification, NSWorkspace.sessionDidResignActiveNotification,
    ]
    for name in names {
        NSWorkspace.shared.notificationCenter.addObserver(
            workspace, selector: #selector(Listener.received(_:)), name: name, object: nil)
    }
    note("listening")
    // The workflow starts the screen saver after 6 s and ends it 8 s later.
    pump(11)
    report.set("screen_saver_process", command("/usr/bin/pgrep", ["-x", "ScreenSaverEngine"]).status == 0)
    pump(14)
    report.set("names", immediately.names)
    report.set("names_default_behaviour", coalescing.names)
    report.set("names_workspace", workspace.names)
    report.set("didstart", immediately.names.contains("com.apple.screensaver.didstart"))
    report.set("didstop", immediately.names.contains("com.apple.screensaver.didstop"))
    let session = (CGSessionCopyCurrentDictionary() as? JSON) ?? [:]
    report.set("locked_afterwards", (session["CGSSessionScreenIsLocked"] as? Bool) ?? false)
    center.removeObserver(immediately)
    center.removeObserver(coalescing)
    NSWorkspace.shared.notificationCenter.removeObserver(workspace)
}

// MARK: - desktop-picture

func pathFacts(_ url: URL?) -> Any {
    guard let url = url else {
        return NSNull()
    }
    var directory: ObjCBool = false
    let exists = FileManager.default.fileExists(atPath: url.path, isDirectory: &directory)
    return ["path": url.path, "exists": exists, "is_directory": directory.boolValue, "extension": url.pathExtension]
}

func optionFacts(_ options: [NSWorkspace.DesktopImageOptionKey: Any]?) -> Any {
    guard let options = options else {
        return NSNull()
    }
    var facts: JSON = [:]
    for (key, value) in options {
        facts[key.rawValue] = String(describing: value)
    }
    return facts
}

func writeColour(to path: String) -> Bool {
    guard let space = CGColorSpace(name: CGColorSpace.sRGB),
        let context = CGContext(
            data: nil, width: 64, height: 64, bitsPerComponent: 8, bytesPerRow: 0, space: space,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
    else {
        return false
    }
    context.setFillColor(CGColor(srgbRed: 1, green: 0.5, blue: 0, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: 64, height: 64))
    guard let image = context.makeImage(),
        let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
    else {
        return false
    }
    return (try? data.write(to: URL(fileURLWithPath: path))) != nil
}

@MainActor
func checkDesktopPicture(_ report: Report, _ cleanup: Cleanup) {
    _ = startApplication(.accessory)
    let path = FileManager.default.currentDirectoryPath + "/probe-desktop.png"
    guard writeColour(to: path) else {
        report.set("error", "no test picture")
        return
    }
    let new = URL(fileURLWithPath: path)
    let workspace = NSWorkspace.shared
    var results: [JSON] = []
    var everySet = true
    var everyRestore = true
    for screen in NSScreen.screens {
        let old = workspace.desktopImageURL(for: screen)
        let options = workspace.desktopImageOptions(for: screen)
        var facts: JSON = ["before": pathFacts(old), "options_before": optionFacts(options)]
        if let old = old {
            cleanup.add { try? workspace.setDesktopImageURL(old, for: screen, options: options ?? [:]) }
        }
        do {
            try workspace.setDesktopImageURL(new, for: screen, options: [:])
            facts["set_error"] = NSNull()
        } catch {
            facts["set_error"] = "\(error)"
        }
        pump(4)
        let after = workspace.desktopImageURL(for: screen)
        facts["after_set"] = pathFacts(after)
        everySet = everySet && after?.path == new.path

        var restored = false
        if let old = old {
            do {
                try workspace.setDesktopImageURL(old, for: screen, options: options ?? [:])
                pump(4)
                let back = workspace.desktopImageURL(for: screen)
                facts["after_restore"] = pathFacts(back)
                facts["options_after"] = optionFacts(workspace.desktopImageOptions(for: screen))
                restored = back?.path == old.path
            } catch {
                facts["restore_error"] = "\(error)"
            }
        }
        everyRestore = everyRestore && restored
        results.append(facts)
        report.set("screens", results)
    }
    report.set("verdict", results.isEmpty || !everySet ? "no" : (everyRestore ? "roundtrip" : "set-only"))
}

// MARK: - finder

func finderPid() -> pid_t? {
    let found = command("/usr/bin/pgrep", ["-x", "Finder"]).output
    return found.split(separator: "\n").first.flatMap { pid_t($0) }
}

func desktopWindows(of pid: pid_t) -> Int {
    let level = Int(CGWindowLevelForKey(.desktopIconWindow))
    return onScreenWindows().filter { ($0["pid"] as? Int) == Int(pid) && ($0["layer"] as? Int) == level }.count
}

// Ends Finder and measures how long the next one takes to run; launchd starts it again.
@MainActor
func restartFinder(_ facts: inout JSON) -> pid_t? {
    guard let old = finderPid() else {
        facts["error"] = "no Finder"
        return nil
    }
    let start = Date()
    kill(old, SIGTERM)
    var new: pid_t?
    pumpUntil(20, {
        new = finderPid()
        return new != nil && new != old
    })
    if new == nil || new == old {
        facts["opened_by_hand"] = command("/usr/bin/open", ["-a", "Finder"]).status == 0
        pumpUntil(10, {
            new = finderPid()
            return new != nil && new != old
        })
        return new == old ? nil : new
    }
    facts["process_seconds"] = Date().timeIntervalSince(start)
    return new
}

@MainActor
func checkFinder(_ report: Report, _ cleanup: Cleanup) {
    _ = startApplication(.prohibited)
    let key = "CreateDesktop" as CFString
    let domain = "com.apple.finder" as CFString
    let old = CFPreferencesCopyAppValue(key, domain)
    report.set("create_desktop_before", orNull(old.map { "\($0)" }))
    let before = finderPid()
    report.set("desktop_windows_before", before.map { desktopWindows(of: $0) } ?? 0)

    var restored = false
    let restore: () -> Void = {
        if !restored {
            restored = true
            CFPreferencesSetAppValue(key, old, domain)
            CFPreferencesAppSynchronize(domain)
        }
    }
    cleanup.add {
        if !restored {
            restore()
            _ = command("/usr/bin/killall", ["Finder"])
        }
    }

    CFPreferencesSetAppValue(key, kCFBooleanFalse, domain)
    report.set("write_synchronized", CFPreferencesAppSynchronize(domain))
    var hidden: JSON = [:]
    let without = restartFinder(&hidden)
    pump(6)
    hidden["desktop_windows"] = without.map { desktopWindows(of: $0) } ?? -1
    report.set("hidden", hidden)

    restore()
    var shown: JSON = [:]
    let start = Date()
    let with = restartFinder(&shown)
    if let with = with {
        if pumpUntil(20, { desktopWindows(of: with) > 0 }) {
            shown["desktop_window_seconds"] = Date().timeIntervalSince(start)
        }
        shown["desktop_windows"] = desktopWindows(of: with)
    }
    report.set("shown", shown)
    let after = CFPreferencesCopyAppValue(key, domain)
    report.set("create_desktop_after", orNull(after.map { "\($0)" }))
}

// MARK: - Main

@MainActor
func runCheck(_ arguments: [String]) -> Int32 {
    let name = arguments.count > 1 ? arguments[1] : ""
    if name == "window" && arguments.count > 3 {
        runWindow(arguments[2], statePath: arguments[3])
        return 0
    }
    let limits: [String: Double] = [
        "virtual-display": 100, "span": 110, "fullscreen": 90, "capture": 30, "notifications": 40,
        "desktop-picture": 40, "finder": 75,
    ]
    guard let limit = limits[name] else {
        note("usage: round-b \(limits.keys.sorted().joined(separator: "|"))")
        return 2
    }
    let report = Report(check: name)
    let cleanup = Cleanup()
    startWatchdog(report, cleanup, seconds: limit)
    switch name {
    case "virtual-display": checkVirtualDisplay(report)
    case "span": checkSpan(report, cleanup)
    case "fullscreen": checkFullscreen(report, cleanup)
    case "capture": checkCapture(report)
    case "notifications": checkNotifications(report)
    case "desktop-picture": checkDesktopPicture(report, cleanup)
    case "finder": checkFinder(report, cleanup)
    default: break
    }
    cleanup.run()
    report.emit(ok: true)
    return 0
}

let status = MainActor.assumeIsolated { runCheck(CommandLine.arguments) }
exit(status)
