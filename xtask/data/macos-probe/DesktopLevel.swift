// DesktopLevel.swift: the throwaway probe of 06-CONTEXT D-01 and D-38 (plan 06-01).
//
// It answers, on a GitHub-hosted macOS runner, whether a desktop-level window can be created,
// seen and captured there and whether OpenGL and Metal work. It is not product code, it is not
// built by Cargo, and it is not a flag of any Sucrose binary. Only
// .github/workflows/macos-probe.yml compiles it (swiftc) and runs it.
//
// Output, in the working directory: probe.json (rewritten after every section, so a crash still
// leaves the earlier results) and one level-<name>.png per finished capture. A failing call is
// recorded as a value; the probe exits 0.
//
// The GL_SILENCE_DEPRECATION macro cannot be defined from Swift; the workflow passes it to the
// C importer with -Xcc.

import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import Metal
import OpenGL
import OpenGL.GL3

typealias JSON = [String: Any]

func note(_ line: String) {
    // Unbuffered, so the log survives a crash behind `| tee`.
    FileHandle.standardOutput.write(Data((line + "\n").utf8))
}

func orNull(_ value: Any?) -> Any {
    if let value = value {
        return value
    }
    return NSNull()
}

final class Report {
    private var root: JSON = [:]

    func set(_ key: String, _ value: Any) {
        root[key] = value
        do {
            let data = try JSONSerialization.data(withJSONObject: root, options: [.prettyPrinted, .sortedKeys])
            try data.write(to: URL(fileURLWithPath: "probe.json"), options: .atomic)
        } catch {
            note("probe.json not written after \(key): \(error)")
        }
        note("section written: \(key)")
    }
}

// MARK: - Session and screens

func sessionFacts() -> JSON {
    var facts: JSON = ["os_version": ProcessInfo.processInfo.operatingSystemVersionString]
    #if arch(arm64)
        facts["arch"] = "arm64"
    #elseif arch(x86_64)
        facts["arch"] = "x86_64"
    #else
        facts["arch"] = "other"
    #endif
    if let current = CGSessionCopyCurrentDictionary() as? JSON {
        facts["cg_session"] = true
        facts["on_console"] = orNull(current["kCGSSessionOnConsoleKey"] as? Bool)
        facts["login_done"] = orNull(current["kCGSessionLoginDoneKey"] as? Bool)
    } else {
        facts["cg_session"] = false
    }
    return facts
}

func rectValue(_ rect: CGRect) -> JSON {
    return [
        "x": Double(rect.origin.x),
        "y": Double(rect.origin.y),
        "width": Double(rect.size.width),
        "height": Double(rect.size.height),
    ]
}

// The SDK imports CGDisplayCreateUUIDFromDisplayID as Unmanaged; the second overload keeps the
// file compiling should an SDK annotate it as an owned CFUUID instead.
func takeUUID(_ value: Unmanaged<CFUUID>?) -> CFUUID? {
    return value?.takeRetainedValue()
}

func takeUUID(_ value: CFUUID?) -> CFUUID? {
    return value
}

@MainActor
func displayID(of screen: NSScreen) -> CGDirectDisplayID? {
    let number = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber
    return number?.uint32Value
}

@MainActor
func screenFacts() -> [JSON] {
    return NSScreen.screens.map { screen -> JSON in
        var facts: JSON = [
            "frame": rectValue(screen.frame),
            "visible_frame": rectValue(screen.visibleFrame),
            "backing_scale": Double(screen.backingScaleFactor),
            "name": screen.localizedName,
            "display_id": NSNull(),
            "uuid": NSNull(),
            "main": false,
        ]
        if let id = displayID(of: screen) {
            facts["display_id"] = Int(id)
            facts["main"] = id == CGMainDisplayID()
            if let uuid = takeUUID(CGDisplayCreateUUIDFromDisplayID(id)) {
                facts["uuid"] = CFUUIDCreateString(nil, uuid) as String
            }
        }
        return facts
    }
}

// MARK: - Event loop

// Serves AppKit events for the given time, so windows are drawn and stay responsive. The probe
// never activates itself.
@MainActor
func pump(_ seconds: TimeInterval) {
    let app = NSApplication.shared
    let deadline = Date(timeIntervalSinceNow: seconds)
    repeat {
        if let event = app.nextEvent(
            matching: .any, until: Date(timeIntervalSinceNow: 0.05), inMode: .default, dequeue: true)
        {
            app.sendEvent(event)
        }
    } while Date() < deadline
}

// MARK: - Window list

func windowList(_ option: CGWindowListOption) -> [JSON] {
    return (CGWindowListCopyWindowInfo(option, kCGNullWindowID) as? [JSON]) ?? []
}

func windowBounds(_ info: JSON) -> Any {
    if let bounds = info[kCGWindowBounds as String] as? NSDictionary,
        let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary)
    {
        return rectValue(rect)
    }
    return NSNull()
}

// What is on screen, front to back: owner names and layers need no permission (window titles
// would). It explains a colour mismatch, for example a dialog over the centre.
func onScreenWindows() -> [JSON] {
    return windowList(.optionOnScreenOnly).map { info -> JSON in
        return [
            "owner": orNull(info[kCGWindowOwnerName as String] as? String),
            "layer": orNull(info[kCGWindowLayer as String] as? Int),
            "bounds": windowBounds(info),
        ]
    }
}

// The window server's view of the probe's own windows.
@MainActor
func ownWindows(_ windows: [NSWindow]) -> [JSON] {
    let pid = Int(ProcessInfo.processInfo.processIdentifier)
    let all = windowList(.optionAll).filter { ($0[kCGWindowOwnerPID as String] as? Int) == pid }
    return windows.map { window -> JSON in
        var facts: JSON = [
            "window_number": window.windowNumber,
            "on_active_space": window.isOnActiveSpace,
            "listed": false,
            "pid": pid,
            "layer": NSNull(),
            "bounds": NSNull(),
            "onscreen": false,
        ]
        if let info = all.first(where: { ($0[kCGWindowNumber as String] as? Int) == window.windowNumber }) {
            facts["listed"] = true
            facts["layer"] = orNull(info[kCGWindowLayer as String] as? Int)
            facts["bounds"] = windowBounds(info)
            // The key is absent for a window that is not on screen.
            facts["onscreen"] = (info[kCGWindowIsOnscreen as String] as? Bool) ?? false
        }
        return facts
    }
}

// MARK: - Capture

struct Capture {
    let status: String
    let exitCode: Int?
    let bytes: Int?
}

// One screencapture of the main display under a 20 s watchdog: an unclickable consent dialog
// must not block the job (06-RESEARCH Pitfall 10).
@MainActor
func capture(to path: String) -> Capture {
    try? FileManager.default.removeItem(atPath: path)
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    process.arguments = ["-x", "-D", "1", path]
    do {
        try process.run()
    } catch {
        note("screencapture did not start: \(error)")
        return Capture(status: "error", exitCode: nil, bytes: nil)
    }
    let deadline = Date(timeIntervalSinceNow: 20)
    while process.isRunning && Date() < deadline {
        pump(0.1)
    }
    if process.isRunning {
        process.terminate()
        let grace = Date(timeIntervalSinceNow: 2)
        while process.isRunning && Date() < grace {
            pump(0.1)
        }
        if process.isRunning {
            kill(process.processIdentifier, SIGKILL)
        }
        process.waitUntilExit()
        try? FileManager.default.removeItem(atPath: path)
        return Capture(status: "timeout", exitCode: nil, bytes: nil)
    }
    process.waitUntilExit()
    let exitCode = Int(process.terminationStatus)
    let attributes = try? FileManager.default.attributesOfItem(atPath: path)
    let bytes = attributes?[.size] as? Int
    let finished = exitCode == 0 && (bytes ?? 0) > 0
    return Capture(status: finished ? "ok" : "error", exitCode: exitCode, bytes: bytes)
}

// The sRGB value (0...1) of one pixel of a PNG, at a relative position from its top left corner.
func pixel(of path: String, atX fractionX: Double, y fractionY: Double) -> [Double]? {
    guard let data = FileManager.default.contents(atPath: path),
        let bitmap = NSBitmapImageRep(data: data),
        let image = bitmap.cgImage
    else {
        return nil
    }
    let x = Int(Double(image.width) * fractionX)
    let y = Int(Double(image.height) * fractionY)
    guard let single = image.cropping(to: CGRect(x: x, y: y, width: 1, height: 1)),
        let space = CGColorSpace(name: CGColorSpace.sRGB)
    else {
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

func matches(_ read: [Double], _ expected: [Double]) -> Bool {
    return zip(read, expected).allSatisfy { abs($0 - $1) <= 0.25 }
}

// MARK: - Window levels

@MainActor
func makeWindow(on screen: NSScreen, level: Int, colour: [Double]) -> NSWindow {
    let window = NSWindow(contentRect: screen.frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.level = NSWindow.Level(rawValue: level)
    window.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
    window.ignoresMouseEvents = true
    window.isOpaque = true
    window.hasShadow = false
    window.backgroundColor = NSColor(
        srgbRed: CGFloat(colour[0]), green: CGFloat(colour[1]), blue: CGFloat(colour[2]), alpha: 1)
    window.setFrame(screen.frame, display: true)
    window.orderFrontRegardless()
    return window
}

@MainActor
func probeLevels(_ report: Report) {
    let desktopLevel = Int(CGWindowLevelForKey(.desktopWindow))
    let iconLevel = Int(CGWindowLevelForKey(.desktopIconWindow))
    // The expected level comes first, so it gets the first capture of the job.
    let candidates: [(name: String, level: Int, colourName: String, colour: [Double])] = [
        ("icon-minus-one", iconLevel - 1, "red", [1, 0, 0]),
        ("desktop", desktopLevel, "green", [0, 1, 0]),
        ("icon", iconLevel, "blue", [0, 0, 1]),
    ]
    var results: [JSON] = []
    var timedOut = false

    for candidate in candidates {
        note("level \(candidate.name) (\(candidate.level))")
        let windows = NSScreen.screens.map { makeWindow(on: $0, level: candidate.level, colour: candidate.colour) }
        pump(2)

        var result: JSON = [
            "name": candidate.name,
            "level": candidate.level,
            "colour": candidate.colourName,
            "windows": ownWindows(windows),
            "on_screen_windows": onScreenWindows(),
            "capture_status": "skipped_after_timeout",
            "capture_exit": NSNull(),
            "capture_bytes": NSNull(),
            "centre_rgb": NSNull(),
            "quarter_rgb": NSNull(),
            "colour_visible": NSNull(),
        ]
        // Written before the capture, so a hang or a crash in it leaves the window-list facts.
        report.set("levels", results + [result])

        if !timedOut {
            let path = "level-\(candidate.name).png"
            let taken = capture(to: path)
            result["capture_status"] = taken.status
            result["capture_exit"] = orNull(taken.exitCode)
            result["capture_bytes"] = orNull(taken.bytes)
            if taken.status == "timeout" {
                timedOut = true
            }
            // Only a finished capture says anything about the colour.
            if taken.status == "ok", let centre = pixel(of: path, atX: 0.5, y: 0.5) {
                result["centre_rgb"] = centre
                result["colour_visible"] = matches(centre, candidate.colour)
                // For diagnosis only: a second point, in case something covers the centre.
                result["quarter_rgb"] = orNull(pixel(of: path, atX: 0.25, y: 0.25))
            }
        }
        results.append(result)
        report.set("levels", results)

        for window in windows {
            window.orderOut(nil)
            window.close()
        }
        pump(1)
    }
}

// MARK: - OpenGL

func glText(_ name: Int32) -> Any {
    guard let text = glGetString(GLenum(name)) else {
        return NSNull()
    }
    return String(cString: text)
}

// Clears the bound framebuffer to a known colour and reads one pixel of it back.
func clearAndRead() -> [Int] {
    glClearColor(0.25, 0.5, 0.75, 1.0)
    glClear(GLbitfield(GL_COLOR_BUFFER_BIT))
    glFinish()
    var read: [UInt8] = [0, 0, 0, 0]
    glReadPixels(0, 0, 1, 1, GLenum(GL_RGBA), GLenum(GL_UNSIGNED_BYTE), &read)
    return read.map { Int($0) }
}

func isClearColour(_ read: [Int]) -> Bool {
    return zip(read, [64, 128, 191, 255]).allSatisfy { abs($0 - $1) <= 3 }
}

@MainActor
func probeOpenGL(name: String, extra: [NSOpenGLPixelFormatAttribute]) -> JSON {
    var result: JSON = [
        "name": name,
        "pixel_format": false,
        "context": false,
        "renderer": NSNull(),
        "version": NSNull(),
        "readback_ok": false,
        "read_rgba": NSNull(),
        "default_framebuffer_status": NSNull(),
        "fbo_readback_ok": false,
        "fbo_read_rgba": NSNull(),
        "gl_error": NSNull(),
    ]
    var attributes: [NSOpenGLPixelFormatAttribute] = [
        NSOpenGLPixelFormatAttribute(NSOpenGLPFAOpenGLProfile),
        NSOpenGLPixelFormatAttribute(NSOpenGLProfileVersion3_2Core),
        NSOpenGLPixelFormatAttribute(NSOpenGLPFADoubleBuffer),
    ]
    attributes.append(contentsOf: extra)
    attributes.append(0)
    guard let format = NSOpenGLPixelFormat(attributes: attributes) else {
        return result
    }
    result["pixel_format"] = true
    guard let context = NSOpenGLContext(format: format, share: nil) else {
        return result
    }
    result["context"] = true

    // A 64 x 64 view in a window that is never ordered in.
    let frame = NSRect(x: 0, y: 0, width: 64, height: 64)
    let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    let view = NSView(frame: frame)
    window.contentView = view
    context.view = view
    context.makeCurrentContext()
    context.update()

    result["renderer"] = glText(GL_RENDERER)
    result["version"] = glText(GL_VERSION)

    let read = clearAndRead()
    result["read_rgba"] = read
    result["readback_ok"] = isClearColour(read)
    result["default_framebuffer_status"] = Int(glCheckFramebufferStatus(GLenum(GL_FRAMEBUFFER)))

    // The same check on an offscreen framebuffer, which does not depend on the hidden window's
    // drawable.
    var framebuffer: GLuint = 0
    var renderbuffer: GLuint = 0
    glGenFramebuffers(1, &framebuffer)
    glBindFramebuffer(GLenum(GL_FRAMEBUFFER), framebuffer)
    glGenRenderbuffers(1, &renderbuffer)
    glBindRenderbuffer(GLenum(GL_RENDERBUFFER), renderbuffer)
    glRenderbufferStorage(GLenum(GL_RENDERBUFFER), GLenum(GL_RGBA8), 64, 64)
    glFramebufferRenderbuffer(
        GLenum(GL_FRAMEBUFFER), GLenum(GL_COLOR_ATTACHMENT0), GLenum(GL_RENDERBUFFER), renderbuffer)
    if glCheckFramebufferStatus(GLenum(GL_FRAMEBUFFER)) == GLenum(GL_FRAMEBUFFER_COMPLETE) {
        let offscreen = clearAndRead()
        result["fbo_read_rgba"] = offscreen
        result["fbo_readback_ok"] = isClearColour(offscreen)
    }
    result["gl_error"] = Int(glGetError())
    glBindFramebuffer(GLenum(GL_FRAMEBUFFER), 0)
    glDeleteFramebuffers(1, &framebuffer)
    glDeleteRenderbuffers(1, &renderbuffer)

    NSOpenGLContext.clearCurrentContext()
    context.clearDrawable()
    window.close()
    return result
}

// MARK: - Main

@MainActor
func runProbe() {
    let report = Report()

    // Written before AppKit connects to the window server: without one, the next lines can abort.
    var session = sessionFacts()
    report.set("session", session)

    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    app.finishLaunching()
    pump(0.5)

    session["screen_count"] = NSScreen.screens.count
    session["frontmost_app"] = orNull(NSWorkspace.shared.frontmostApplication?.localizedName)
    report.set("session", session)
    report.set("screens", screenFacts())

    probeLevels(report)

    var contexts: [JSON] = []
    contexts.append(
        probeOpenGL(name: "accelerated", extra: [NSOpenGLPixelFormatAttribute(NSOpenGLPFAAccelerated)]))
    report.set("opengl", contexts)
    contexts.append(
        probeOpenGL(
            name: "software",
            extra: [
                NSOpenGLPixelFormatAttribute(NSOpenGLPFARendererID),
                NSOpenGLPixelFormatAttribute(kCGLRendererGenericFloatID),
            ]))
    report.set("opengl", contexts)

    let devices = MTLCopyAllDevices().map { device -> JSON in
        return ["name": device.name, "low_power": device.isLowPower]
    }
    report.set("metal", devices)
}

MainActor.assumeIsolated {
    runProbe()
}
exit(0)
