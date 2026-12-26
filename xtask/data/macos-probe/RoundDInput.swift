// RoundDInput.swift: the throwaway probe of Round D for input, desktop focus, what a web page behind the desktop gets
// and can capture, the panes of System Settings and the languages of a bundle (plan 06-53, 06-CONTEXT D-11, D-13,
// D-15, D-26 and D-61).
//
// It is not product code, it is not built by Cargo and it is not a flag of any Sucrose binary. Only
// .github/workflows/macos-probe.yml compiles it (swiftc) and runs it on a GitHub-hosted macOS image: one process per
// check, each under a time limit, as a plain program and as the throwaway apps ProbeI.app and ProbeE.app. Events are
// posted and windows are moved on that throwaway machine only.
//
//     round-d-input mouse <seconds>    what a global monitor of NSEvent receives from the mouse
//     round-d-input post <words>       posts events: move x y, click x y, rightclick x y, drag x y x y,
//                                      wheel lines|pixels n, key code [shift|option|command|control], wait ms,
//                                      window <owner>, beside <owner>, list <owner>. A coordinate is a number of points
//                                      from the top left of the main display, "mid", "end" or "here", the last three
//                                      also with +n or -n
//     round-d-input keys <seconds>     what listen-only event taps receive, before and after the permission
//     round-d-input focus <seconds>    what Accessibility says about the Finder's focused window and element, its desktop and
//                                      the whole system's focus, and which notifications the Finder sends
//     round-d-input page plain|key     what a web view behind the desktop gets from events handed to it
//     round-d-input capture on|off     what a page may capture, with WebKit's screen capture switch left on or set off
//     round-d-input languages          which localization of the bundle macOS picks
//     round-d-input pane <pane>        the title of the front window of System Settings
//
// Options and output are those of RoundDAudio.swift: "--out <stem>" for an app opened by macOS (<stem>.pid, .partial,
// .json and .log), "--watch <seconds>" for the time after which a check that has not ended is given up. Without "--out"
// each check prints exactly one JSON object on stdout and notes on stderr, and writes every fact at once to the file
// named by ROUND_D_PARTIAL. A check never waits for input. "ok" says that the check ran to its end, not that the answer
// is yes.
//
// Nothing typed is recorded: the tap of "keys" gets every key event of the hosted session, but only an event that carries
// the mark of this program's own poster is read and printed; of all others the number only.

import AVFoundation
import AppKit
import ApplicationServices
import CoreGraphics
import Darwin
import Foundation
import IOKit.hidsystem
import WebKit

typealias JSON = [String: Any]

enum Probe {
    // The mark of the probe's own poster: every key and mouse event it makes carries it in eventSourceUserData.
    static let mark: Int64 = 0x5375_6372_6F73
}

// MARK: - The report

func note(_ line: String) {
    // Unbuffered, so the notes survive a kill.
    FileHandle.standardError.write(Data((line + "\n").utf8))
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

// The facts of one check. Used from the main thread and from the watchdog.
final class Report: @unchecked Sendable {
    private let lock = NSLock()
    private var facts: JSON
    private var printed = false
    private let out: String?
    private let partial: String?

    init(check: String, arguments: [String], out: String?) {
        self.out = out
        partial = out.map { $0 + ".partial" } ?? ProcessInfo.processInfo.environment["ROUND_D_PARTIAL"]
        facts = [
            "check": check, "program": "round-d-input", "arguments": arguments, "pid": Int(getpid()),
            "bundle": Bundle.main.bundleIdentifier ?? "none",
        ]
    }

    // Both callers hold the lock.
    private func writePartial() {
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
        let cleaned = clean(value)
        facts[key] = cleaned
        let text = "\(cleaned)"
        note(text.count <= 600 ? "\(key) = \(text)" : "\(key) = (\(text.count) characters)")
        writePartial()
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
        if let out = out {
            try? jsonLine(facts).write(to: URL(fileURLWithPath: out + ".json"), options: .atomic)
        } else {
            FileHandle.standardOutput.write(jsonLine(facts))
        }
    }
}

// The checks need the main thread for themselves, so another one watches the time.
func startWatchdog(_ report: Report, seconds: Double) {
    Thread.detachNewThread {
        Thread.sleep(forTimeInterval: seconds)
        note("watchdog: the check did not finish in \(seconds) s")
        report.set("watchdog", true)
        report.emit(ok: false)
        _exit(3)
    }
}

// Seconds since 1970 with milliseconds, to put the events beside the steps of the job.
func epoch() -> Double {
    (Date().timeIntervalSince1970 * 1000).rounded() / 1000
}

// MARK: - The application, the event loop, the windows and the screen

// Serves AppKit's events, and with them the main run loop, for the given time.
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
func startApplication() {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    app.finishLaunching()
    pump(0.2)
}

struct SeenWindow {
    let owner: String
    let name: String?
    let pid: Int
    let layer: Int
    let bounds: CGRect
}

// The windows on screen, front to back. Owner, layer and bounds need no permission; a name of another program's window
// needs screen recording, and is only read for System Settings.
func onScreenWindows() -> [SeenWindow] {
    let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [JSON]) ?? []
    return list.map { window in
        var bounds = CGRect.zero
        if let value = window[kCGWindowBounds as String] as? NSDictionary,
            let rect = CGRect(dictionaryRepresentation: value as CFDictionary)
        {
            bounds = rect
        }
        return SeenWindow(
            owner: (window[kCGWindowOwnerName as String] as? String) ?? "",
            name: window[kCGWindowName as String] as? String,
            pid: (window[kCGWindowOwnerPID as String] as? Int) ?? 0,
            layer: (window[kCGWindowLayer as String] as? Int) ?? 0,
            bounds: bounds)
    }
}

func rectFacts(_ rect: CGRect) -> [Int] {
    [Int(rect.origin.x), Int(rect.origin.y), Int(rect.width), Int(rect.height)]
}

func pointFacts(_ point: CGPoint) -> [Int] {
    [Int(point.x), Int(point.y)]
}

// The size of the main display in the global coordinates of CGEvent.
func mainSize() -> CGSize {
    CGDisplayBounds(CGMainDisplayID()).size
}

// The programs that show macOS's permission questions and have a window on screen.
func questionOwners() -> [String] {
    let askers = ["UserNotificationCenter", "universalAccessAuthWarn"]
    return Array(Set(onScreenWindows().map { $0.owner }.filter { askers.contains($0) })).sorted()
}

// MARK: - mouse

func mouseKind(_ type: NSEvent.EventType) -> String {
    switch type {
    case .mouseMoved: return "moved"
    case .leftMouseDragged: return "left_dragged"
    case .rightMouseDragged: return "right_dragged"
    case .otherMouseDragged: return "other_dragged"
    case .leftMouseDown: return "left_down"
    case .leftMouseUp: return "left_up"
    case .rightMouseDown: return "right_down"
    case .rightMouseUp: return "right_up"
    case .scrollWheel: return "wheel"
    default: return "other"
    }
}

// Where a point of the main display lies, by the places the job posts to.
func region(_ point: CGPoint) -> String {
    let screen = mainSize()
    if point.x < 0 || point.y < 0 || point.x >= screen.width || point.y >= screen.height {
        return "outside"
    }
    if point.y < 30 {
        return "menubar"
    }
    if point.y >= screen.height - 90 {
        return "dock"
    }
    let inTextEdit = onScreenWindows().contains {
        $0.owner == "TextEdit" && $0.layer == 0 && $0.bounds.contains(point)
    }
    return inTextEdit ? "window" : "desktop"
}

final class MouseTally {
    var totals: [String: Int] = [:]
    var thisSecond: [String: Int] = [:]
    var places: [String: [String: Int]] = [:]
    var last: [String: [Int]] = [:]
    var events: [[Any]] = []

    func add(_ event: NSEvent) {
        let kind = mouseKind(event.type)
        // The global coordinates of CGEvent: points from the top left of the main display.
        let point = event.cgEvent?.location ?? CGPoint(x: -1, y: -1)
        let place = region(point)
        totals[kind, default: 0] += 1
        thisSecond[kind, default: 0] += 1
        places[place, default: [:]][kind, default: 0] += 1
        last[kind] = pointFacts(point)
        if events.count < 150 {
            events.append([epoch(), kind, Int(point.x), Int(point.y), place])
        }
    }

    func count(_ kinds: [String]) -> Int {
        kinds.reduce(0) { $0 + (totals[$1] ?? 0) }
    }
}

@MainActor
func checkMouse(_ report: Report, seconds: Int) {
    report.set("accessibility_trusted", AXIsProcessTrusted())
    report.set("listen_preflight", CGPreflightListenEventAccess())
    report.set("screen", [Int(mainSize().width), Int(mainSize().height)])
    let tally = MouseTally()
    let mask: NSEvent.EventTypeMask = [
        .mouseMoved, .leftMouseDragged, .rightMouseDragged, .otherMouseDragged, .leftMouseDown, .leftMouseUp,
        .rightMouseDown, .rightMouseUp, .scrollWheel,
    ]
    let monitor = NSEvent.addGlobalMonitorForEvents(matching: mask) { event in
        tally.add(event)
    }
    report.set("monitor_made", monitor != nil)
    var perSecond: [JSON] = []
    for second in 1...max(seconds, 1) {
        tally.thisSecond = [:]
        pump(1)
        perSecond.append([
            "second": second, "epoch": epoch(), "counts": tally.thisSecond,
            "front": NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "none",
        ])
        report.set("per_second", perSecond)
        report.set("totals", tally.totals)
        report.set("where", tally.places)
        report.set("last", tally.last)
        report.set("events", tally.events)
    }
    if let monitor = monitor {
        NSEvent.removeMonitor(monitor)
    }
    report.set("moved", tally.count(["moved"]))
    report.set("down", tally.count(["left_down", "right_down"]))
    report.set("up", tally.count(["left_up", "right_up"]))
    report.set("dragged", tally.count(["left_dragged", "right_dragged", "other_dragged"]))
    report.set("wheel", tally.count(["wheel"]))
}

// MARK: - post

func cursor() -> CGPoint {
    CGEvent(source: nil)?.location ?? CGPoint(x: -1, y: -1)
}

// One coordinate word: a number, or "mid", "end" or "here" with an optional +n or -n.
func coordinate(_ word: String, length: CGFloat, here: CGFloat) -> CGFloat? {
    for (prefix, base) in [("mid", length / 2), ("end", length), ("here", here)] where word.hasPrefix(prefix) {
        let rest = word.dropFirst(prefix.count)
        if rest.isEmpty {
            return base
        }
        return Double(rest).map { base + CGFloat($0) }
    }
    return Double(word).map { CGFloat($0) }
}

func postMouse(_ type: CGEventType, _ point: CGPoint, button: CGMouseButton = .left, clicks: Int64 = 0) {
    guard let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point, mouseButton: button)
    else {
        return
    }
    event.setIntegerValueField(.eventSourceUserData, value: Probe.mark)
    if clicks > 0 {
        event.setIntegerValueField(.mouseEventClickState, value: clicks)
    }
    event.post(tap: .cghidEventTap)
    Thread.sleep(forTimeInterval: 0.1)
}

func postKey(_ code: CGKeyCode, flags: CGEventFlags) {
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down) else {
            continue
        }
        event.flags = flags
        event.setIntegerValueField(.eventSourceUserData, value: Probe.mark)
        event.post(tap: .cghidEventTap)
        Thread.sleep(forTimeInterval: 0.05)
    }
}

func postWheel(_ units: CGScrollEventUnit, _ amount: Int32) {
    guard let event = CGEvent(
        scrollWheelEvent2Source: nil, units: units, wheelCount: 1, wheel1: amount, wheel2: 0, wheel3: 0)
    else {
        return
    }
    event.setIntegerValueField(.eventSourceUserData, value: Probe.mark)
    event.post(tap: .cghidEventTap)
    Thread.sleep(forTimeInterval: 0.1)
}

// The first ordinary window of a program.
func windowsOf(_ owner: String) -> [SeenWindow] {
    onScreenWindows().filter { $0.owner == owner && $0.layer == 0 }
}

// A point of the desktop that no ordinary window of the program covers.
func pointBeside(_ owner: String) -> CGPoint? {
    let screen = mainSize()
    let candidates = [
        CGPoint(x: 60, y: screen.height / 2), CGPoint(x: screen.width - 200, y: screen.height / 2),
        CGPoint(x: screen.width / 2, y: screen.height - 140), CGPoint(x: 60, y: screen.height - 140),
        CGPoint(x: screen.width / 2, y: 60),
    ]
    let windows = windowsOf(owner)
    return candidates.first { point in !windows.contains { $0.bounds.contains(point) } }
}

let modifierWords: [String: CGEventFlags] = [
    "shift": .maskShift, "option": .maskAlternate, "command": .maskCommand, "control": .maskControl,
]

func runPost(_ report: Report, _ words: [String]) {
    report.set("post_access", CGPreflightPostEventAccess())
    report.set("screen", [Int(mainSize().width), Int(mainSize().height)])
    var done: [JSON] = []
    var missed = 0
    var index = 0

    func next() -> String? {
        guard index < words.count else {
            return nil
        }
        defer { index += 1 }
        return words[index]
    }
    func nextPoint() -> CGPoint? {
        let screen = mainSize()
        let here = cursor()
        guard let first = next(), let x = coordinate(first, length: screen.width, here: here.x),
            let second = next(), let y = coordinate(second, length: screen.height, here: here.y)
        else {
            return nil
        }
        return CGPoint(x: x, y: y)
    }
    // A move that did not arrive shows that posting is refused.
    func moveTo(_ point: CGPoint) {
        postMouse(.mouseMoved, point)
        let there = cursor()
        let screen = mainSize()
        let inside = point.x >= 0 && point.y >= 0 && point.x < screen.width && point.y < screen.height
        if inside && (abs(there.x - point.x) > 2 || abs(there.y - point.y) > 2) {
            missed += 1
        }
    }
    func record(_ what: String, _ point: CGPoint?, _ more: JSON = [:]) {
        var entry: JSON = more
        entry["epoch"] = epoch()
        entry["do"] = what
        if let point = point {
            entry["to"] = pointFacts(point)
        }
        entry["cursor"] = pointFacts(cursor())
        done.append(entry)
        report.set("done", done)
    }

    while let verb = next() {
        switch verb {
        case "move":
            guard let point = nextPoint() else {
                report.set("error", "move without a point")
                return
            }
            moveTo(point)
            record(verb, point)
        case "click", "rightclick":
            guard let point = nextPoint() else {
                report.set("error", "click without a point")
                return
            }
            moveTo(point)
            if verb == "click" {
                postMouse(.leftMouseDown, point, clicks: 1)
                postMouse(.leftMouseUp, point, clicks: 1)
            } else {
                postMouse(.rightMouseDown, point, button: .right, clicks: 1)
                postMouse(.rightMouseUp, point, button: .right, clicks: 1)
            }
            record(verb, point)
        case "drag":
            guard let start = nextPoint(), let end = nextPoint() else {
                report.set("error", "drag without two points")
                return
            }
            moveTo(start)
            postMouse(.leftMouseDown, start, clicks: 1)
            for step in 1...5 {
                let part = CGFloat(step) / 5
                let point = CGPoint(x: start.x + (end.x - start.x) * part, y: start.y + (end.y - start.y) * part)
                postMouse(.leftMouseDragged, point)
            }
            postMouse(.leftMouseUp, end, clicks: 1)
            record(verb, end, ["from": pointFacts(start)])
        case "wheel":
            guard let unit = next(), let amount = next().flatMap({ Int32($0) }) else {
                report.set("error", "wheel without a unit and an amount")
                return
            }
            postWheel(unit == "lines" ? .line : .pixel, amount)
            record("\(verb) \(unit) \(amount)", nil)
        case "key":
            guard let code = next().flatMap({ CGKeyCode($0) }) else {
                report.set("error", "key without a code")
                return
            }
            var flags: CGEventFlags = []
            var held: [String] = []
            while index < words.count, let flag = modifierWords[words[index]] {
                flags.insert(flag)
                held.append(words[index])
                index += 1
            }
            postKey(code, flags: flags)
            record("\(verb) \(code)", nil, ["modifiers": held])
        case "wait":
            guard let milliseconds = next().flatMap({ Int($0) }) else {
                report.set("error", "wait without a time")
                return
            }
            Thread.sleep(forTimeInterval: Double(milliseconds) / 1000)
        case "window":
            guard let owner = next() else {
                report.set("error", "window without a program")
                return
            }
            if let found = windowsOf(owner).first {
                let point = CGPoint(x: found.bounds.midX, y: found.bounds.midY)
                moveTo(point)
                record("\(verb) \(owner)", point, ["bounds": rectFacts(found.bounds)])
            } else {
                record("\(verb) \(owner)", nil, ["bounds": "no window"])
            }
        case "beside":
            guard let owner = next() else {
                report.set("error", "beside without a program")
                return
            }
            if let point = pointBeside(owner) {
                moveTo(point)
                postMouse(.leftMouseDown, point, clicks: 1)
                postMouse(.leftMouseUp, point, clicks: 1)
                record("\(verb) \(owner)", point)
            } else {
                record("\(verb) \(owner)", nil, ["error": "no free point"])
            }
        case "list":
            guard let owner = next() else {
                report.set("error", "list without a program")
                return
            }
            record("\(verb) \(owner)", nil, ["windows": windowsOf(owner).map { rectFacts($0.bounds) }])
        default:
            report.set("error", "unknown word: \(verb)")
            return
        }
    }
    report.set("moves_missed", missed)
    // The events are delivered after the calls have returned.
    Thread.sleep(forTimeInterval: 0.3)
}

// How long the words of "post" wait, for the watchdog.
func waitsOf(_ words: [String]) -> Double {
    var total = 0.0
    for (word, value) in zip(words, words.dropFirst()) where word == "wait" {
        total += (Double(value) ?? 0) / 1000
    }
    return total
}

// MARK: - keys

func codePoints(_ text: String) -> [String] {
    text.unicodeScalars.map { String(format: "U+%04X", $0.value) }
}

final class KeyLog {
    var details: [JSON] = []
    var disabledByTimeout = 0
    var disabledByUser = 0
}

final class KeyTap {
    private let name: String
    private let log: KeyLog
    private var port: CFMachPort?
    private var source: CFRunLoopSource?
    private(set) var marked = 0
    private(set) var other = 0

    init(name: String, log: KeyLog) {
        self.name = name
        self.log = log
    }

    // A listen-only tap for key down, up and flags on the main run loop. false when macOS makes none.
    func open() -> Bool {
        let down = CGEventMask(1) << CGEventType.keyDown.rawValue
        let up = CGEventMask(1) << CGEventType.keyUp.rawValue
        let flags = CGEventMask(1) << CGEventType.flagsChanged.rawValue
        // The object outlives the tap: the caller keeps it until the process ends.
        guard let made = CGEvent.tapCreate(
            tap: .cgSessionEventTap, place: .headInsertEventTap, options: .listenOnly,
            eventsOfInterest: down | up | flags, callback: keyTapCallback,
            userInfo: Unmanaged.passUnretained(self).toOpaque())
        else {
            return false
        }
        let loopSource = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, made, 0)
        CFRunLoopAddSource(CFRunLoopGetMain(), loopSource, .commonModes)
        CGEvent.tapEnable(tap: made, enable: true)
        port = made
        source = loopSource
        return true
    }

    func close() {
        if let port = port {
            CGEvent.tapEnable(tap: port, enable: false)
            if let source = source {
                CFRunLoopRemoveSource(CFRunLoopGetMain(), source, .commonModes)
            }
            CFMachPortInvalidate(port)
        }
        port = nil
        source = nil
    }

    func handle(_ type: CGEventType, _ event: CGEvent) {
        if type == .tapDisabledByTimeout || type == .tapDisabledByUserInput {
            if type == .tapDisabledByTimeout {
                log.disabledByTimeout += 1
            } else {
                log.disabledByUser += 1
            }
            if let port = port {
                CGEvent.tapEnable(tap: port, enable: true)
            }
            return
        }
        // Without the mark of the probe's own poster nothing of the event is read.
        if event.getIntegerValueField(.eventSourceUserData) != Probe.mark {
            other += 1
            return
        }
        marked += 1
        if log.details.count >= 60 {
            return
        }
        var facts: JSON = [
            "tap": name, "epoch": epoch(), "type": Int(type.rawValue),
            "code": Int(event.getIntegerValueField(.keyboardEventKeycode)),
            "flags": String(event.flags.rawValue, radix: 16),
        ]
        // NSEvent raises an exception when a flags event is asked for its characters.
        if type == .keyDown || type == .keyUp {
            var units = [UniChar](repeating: 0, count: 8)
            var length = 0
            event.keyboardGetUnicodeString(maxStringLength: 8, actualStringLength: &length, unicodeString: &units)
            facts["unicode_string"] = codePoints(String(utf16CodeUnits: units, count: min(length, 8)))
            if let converted = NSEvent(cgEvent: event) {
                facts["characters"] = codePoints(converted.characters ?? "")
                facts["ignoring_modifiers"] = codePoints(converted.charactersIgnoringModifiers ?? "")
            } else {
                facts["characters"] = "no NSEvent"
            }
        }
        log.details.append(facts)
    }
}

// A function without captures, as the C callback has to be.
func keyTapCallback(
    proxy: CGEventTapProxy, type: CGEventType, event: CGEvent, userInfo: UnsafeMutableRawPointer?
) -> Unmanaged<CGEvent>? {
    if let userInfo = userInfo {
        Unmanaged<KeyTap>.fromOpaque(userInfo).takeUnretainedValue().handle(type, event)
    }
    return Unmanaged.passUnretained(event)
}

func listenAccess() -> Int {
    Int(IOHIDCheckAccess(kIOHIDRequestTypeListenEvent).rawValue)
}

@MainActor
func checkKeys(_ report: Report, seconds: Int) {
    // Both answers before anything else: 0 granted, 1 denied, 2 unknown for IOHIDCheckAccess.
    report.set("preflight_before", CGPreflightListenEventAccess())
    report.set("iohid_before", listenAccess())
    let log = KeyLog()
    let first = KeyTap(name: "first", log: log)
    report.set("first_tap_made", first.open())
    var taps: [KeyTap] = [first]
    var rows: [JSON] = []
    var asked: [String] = []
    var freshTotal = 0
    var firstHeard: Int?
    var freshHeard: Int?
    for second in 1...max(seconds, 1) {
        let fresh = KeyTap(name: "fresh", log: log)
        let freshMade = fresh.open()
        taps.append(fresh)
        let marked = first.marked
        let other = first.other
        pump(1)
        rows.append([
            "second": second, "epoch": epoch(), "preflight": CGPreflightListenEventAccess(), "iohid": listenAccess(),
            "first": first.marked - marked, "first_other": first.other - other, "fresh_made": freshMade,
            "fresh": fresh.marked, "fresh_other": fresh.other,
            "front": NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "none",
        ])
        fresh.close()
        freshTotal += fresh.marked
        if firstHeard == nil && first.marked > 0 {
            firstHeard = second
        }
        if freshHeard == nil && fresh.marked > 0 {
            freshHeard = second
        }
        for owner in questionOwners() where !asked.contains(owner) {
            asked.append(owner)
        }
        report.set("rows", rows)
        report.set("events", log.details)
        report.set("first_total", first.marked)
        report.set("fresh_total", freshTotal)
        report.set("question", asked)
    }
    report.set("first_heard_in_second", firstHeard ?? 0)
    report.set("fresh_heard_in_second", freshHeard ?? 0)
    report.set("disabled_by_timeout", log.disabledByTimeout)
    report.set("disabled_by_user_input", log.disabledByUser)
    first.close()
    // Every tap object lives until here.
    report.set("taps_tried", taps.count)
}

// MARK: - focus

func attribute(_ element: AXUIElement, _ name: String) -> (AXError, CFTypeRef?) {
    var value: CFTypeRef?
    let error = AXUIElementCopyAttributeValue(element, name as CFString, &value)
    return (error, value)
}

// An attribute's value as an element, with the messaging timeout of this check; nil when it is none.
func asElement(_ value: CFTypeRef?) -> AXUIElement? {
    guard let found = value, CFGetTypeID(found) == AXUIElementGetTypeID() else {
        return nil
    }
    let element = found as! AXUIElement
    AXUIElementSetMessagingTimeout(element, 1)
    return element
}

// Role and subrole of an element, with the AXError where macOS gives none. No title is read.
func roleFacts(_ element: AXUIElement) -> JSON {
    var facts: JSON = [:]
    for (key, part) in [("role", "AXRole"), ("subrole", "AXSubrole")] {
        let (partError, partValue) = attribute(element, part)
        facts[key] = (partValue as? String) ?? "error \(partError.rawValue)"
    }
    return facts
}

// What an attribute names: the AXError of the call, role and subrole, and the element itself.
func focusedFacts(_ element: AXUIElement, _ name: String) -> (JSON, AXUIElement?) {
    let (error, value) = attribute(element, name)
    var facts: JSON = ["error": Int(error.rawValue)]
    guard error == .success, let found = asElement(value) else {
        return (facts, nil)
    }
    for (key, fact) in roleFacts(found) {
        facts[key] = fact
    }
    return (facts, found)
}

// The yes or no of an attribute, or the AXError.
func flag(_ element: AXUIElement, _ name: String) -> Any {
    let (error, value) = attribute(element, name)
    if error == .success, let answer = value as? Bool {
        return answer
    }
    return "error \(error.rawValue)"
}

// The last element below the application on the way up from this one, in at most 12 steps, and the AXError that ended the
// way before the application was reached.
func topmost(_ element: AXUIElement) -> (AXUIElement, AXError) {
    var top = element
    for _ in 0..<12 {
        let (error, value) = attribute(top, "AXParent")
        guard error == .success, let parent = asElement(value) else {
            return (top, error)
        }
        if (attribute(parent, "AXRole").1 as? String) == "AXApplication" {
            return (top, .success)
        }
        top = parent
    }
    return (top, .failure)
}

// The desktop of the Finder: the child of the application with the role AXScrollArea. With no window open it is the
// Finder's focused window as well.
func desktopOf(_ application: AXUIElement) -> (JSON, AXUIElement?) {
    let (error, value) = attribute(application, "AXChildren")
    var facts: JSON = ["error": Int(error.rawValue)]
    var roles: [String] = []
    var desktop: AXUIElement?
    for child in (value as? [AnyObject]) ?? [] {
        guard roles.count < 12, let element = asElement(child) else {
            break
        }
        let (roleError, role) = attribute(element, "AXRole")
        roles.append((role as? String) ?? "error \(roleError.rawValue)")
        if roles.last == "AXScrollArea" {
            desktop = element
            break
        }
    }
    facts["children"] = roles
    guard let found = desktop else {
        return (facts, nil)
    }
    for (key, fact) in roleFacts(found) {
        facts[key] = fact
    }
    facts["focused"] = flag(found, "AXFocused")
    let (childError, childValue) = attribute(found, "AXChildren")
    var first: JSON = ["error": Int(childError.rawValue)]
    if let child = asElement((childValue as? [AnyObject])?.first) {
        for (key, fact) in roleFacts(child) {
            first[key] = fact
        }
        first["focused"] = flag(child, "AXFocused")
    }
    facts["first_child"] = first
    return (facts, found)
}

// Which of the two an element is.
func which(_ element: AXUIElement, window: AXUIElement?, desktop: AXUIElement?) -> String {
    if let desktop = desktop, CFEqual(element, desktop) {
        return "desktop"
    }
    if let window = window, CFEqual(element, window) {
        return "window"
    }
    return "neither"
}

// What the whole system calls focused: whether that program is the Finder, and what the element stands in.
func systemFacts(finder: pid_t) -> JSON {
    let system = AXUIElementCreateSystemWide()
    // On this element the timeout is that of every call of the process.
    AXUIElementSetMessagingTimeout(system, 1)
    let (applicationFacts, program) = focusedFacts(system, "AXFocusedApplication")
    var application = applicationFacts
    if let running = program {
        var owner: pid_t = 0
        let error = AXUIElementGetPid(running, &owner)
        if error == .success {
            application["finder"] = (owner == finder)
        } else {
            application["finder"] = "error \(error.rawValue)"
        }
    }
    let (elementFacts, focused) = focusedFacts(system, "AXFocusedUIElement")
    var element = elementFacts
    if let found = focused {
        let (top, error) = topmost(found)
        element["topmost"] = roleFacts(top)
        element["topmost_error"] = Int(error.rawValue)
    }
    return ["application": application, "element": element]
}

// The Finder's notifications of a moved focus, in the order they came. Used on the main thread only.
final class FocusLog {
    var second = 0
    var events: [JSON] = []
}

// A function without captures, as the C callback has to be.
func focusCallback(
    observer: AXObserver, element: AXUIElement, notification: CFString, context: UnsafeMutableRawPointer?
) {
    guard let context = context else {
        return
    }
    let log = Unmanaged<FocusLog>.fromOpaque(context).takeUnretainedValue()
    if log.events.count >= 150 {
        return
    }
    let came = epoch()
    AXUIElementSetMessagingTimeout(element, 1)
    var event = roleFacts(element)
    event["name"] = notification as String
    event["second"] = log.second
    event["epoch"] = came
    log.events.append(event)
}

// One observer on the Finder's application element. macOS refuses the notifications without the permission, so those it
// refused are asked for again in the next second.
final class FocusWatch {
    let log = FocusLog()
    private(set) var facts: JSON = [:]
    private var observer: AXObserver?
    private var refused = ["AXFocusedUIElementChanged", "AXFocusedWindowChanged", "AXMainWindowChanged"]

    func listen(_ application: AXUIElement, finder: pid_t) {
        if observer == nil {
            var made: AXObserver?
            let error = AXObserverCreate(finder, focusCallback, &made)
            facts["create_error"] = Int(error.rawValue)
            guard error == .success, let created = made else {
                return
            }
            CFRunLoopAddSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(created), .commonModes)
            observer = created
        }
        guard let observer = observer else {
            return
        }
        var left: [String] = []
        for name in refused {
            // The log outlives the observer: stop() comes before the end of the object that holds both.
            let context = Unmanaged.passUnretained(log).toOpaque()
            let error = AXObserverAddNotification(observer, application, name as CFString, context)
            facts[name] = ["error": Int(error.rawValue), "second": log.second]
            if error != .success {
                left.append(name)
            }
        }
        refused = left
    }

    func stop() {
        if let observer = observer {
            CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .commonModes)
        }
        observer = nil
    }
}

@MainActor
func checkFocus(_ report: Report, seconds: Int) {
    report.set("trusted_before", AXIsProcessTrusted())
    let watch = FocusWatch()
    let end = Date(timeIntervalSinceNow: Double(seconds) + 5)
    var rows: [JSON] = []
    for second in 1...max(seconds, 1) {
        let began = Date()
        watch.log.second = second
        var row: JSON = [
            "second": second, "epoch": epoch(), "trusted": AXIsProcessTrusted(),
            "front": NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "none",
        ]
        if let finder = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first {
            let application = AXUIElementCreateApplication(finder.processIdentifier)
            AXUIElementSetMessagingTimeout(application, 1)
            let (windowFacts, windowElement) = focusedFacts(application, "AXFocusedWindow")
            let (elementFacts, focused) = focusedFacts(application, "AXFocusedUIElement")
            var window = windowFacts
            var element = elementFacts
            // Role and subrole stay the window's after a click on the desktop beside it (run 51997365085), so everything else
            // that could tell the two apart. A Finder that does not answer costs a second a call: such a row ends early.
            func late() -> Bool {
                Date().timeIntervalSince(began) > 2
            }
            if !late() {
                watch.listen(application, finder: finder.processIdentifier)
            }
            if !late() {
                row["main_window"] = focusedFacts(application, "AXMainWindow").0
                row["frontmost"] = flag(application, "AXFrontmost")
            }
            var desktopElement: AXUIElement?
            if !late() {
                let (desktopFacts, found) = desktopOf(application)
                row["desktop"] = desktopFacts
                desktopElement = found
            }
            if !late(), let found = windowElement {
                window["main"] = flag(found, "AXMain")
                window["focused"] = flag(found, "AXFocused")
            }
            if !late(), let found = focused {
                element["focused"] = flag(found, "AXFocused")
                let (holderError, holder) = attribute(found, "AXWindow")
                if let holding = asElement(holder) {
                    element["window_is"] = which(holding, window: windowElement, desktop: desktopElement)
                } else {
                    element["window_is"] = "error \(holderError.rawValue)"
                }
                let (top, topError) = topmost(found)
                element["topmost"] = roleFacts(top)
                element["topmost_error"] = Int(topError.rawValue)
                element["topmost_is"] = which(top, window: windowElement, desktop: desktopElement)
            }
            if !late() {
                row["system"] = systemFacts(finder: finder.processIdentifier)
            }
            row["ended_early"] = late()
            row["window"] = window
            row["element"] = element
        } else {
            row["finder"] = "not running"
        }
        row["read_ms"] = Int(Date().timeIntervalSince(began) * 1000)
        rows.append(row)
        report.set("rows", rows)
        report.set("observer", watch.facts)
        report.set("notifications", watch.log.events)
        // A row lasts a second with its reading, so that the rows stay beside the states of the job.
        pump(max(0.2, 1 - Date().timeIntervalSince(began)))
        if Date() > end {
            break
        }
    }
    watch.stop()
    report.set("notifications", watch.log.events)
}

// MARK: - Web views behind the desktop

let pageScheme = "sucrose-wallpaper"
let pageOrigin = "sucrose-wallpaper://sucrose.wallpaper.engine"

// A box that changes under :hover, and a list of the events the page received.
let inputPage = """
    <!doctype html>
    <html><head><meta charset="utf-8"><style>
    html, body { margin: 0; width: 100%; height: 100%; overflow: hidden; background: #333; }
    #box { position: absolute; left: 100px; top: 100px; width: 200px; height: 200px; background: #c33; }
    #box:hover { background: #3c3; }
    </style></head><body tabindex="0"><div id="box"></div>
    <script>
    var seen = [], counts = {}, hovered = false, dragged = false;
    var box = document.getElementById('box');
    function keep(e) {
      // WebKit fills e.buttons from the real mouse, which nobody holds here; e.which comes from the event itself.
      var drag = e.type === 'mousemove' && e.which === 1;
      var name = (drag ? 'dragmove' : e.type) + (e.isTrusted ? '' : ':untrusted');
      counts[name] = (counts[name] || 0) + 1;
      var hover = box.matches(':hover');
      // Only a move without a button proves hover: a press sets :hover by itself, before the mouseover it sends first.
      if (hover && e.isTrusted && e.type === 'mousemove' && !drag) { hovered = true; }
      if (e.isTrusted && drag) { dragged = true; }
      if (counts[name] > 4) { return; }
      seen.push({type: e.type, trusted: e.isTrusted, target: e.target.id || e.target.nodeName, buttons: e.buttons,
        which: e.which, button: e.button, x: e.clientX, y: e.clientY, dx: e.deltaX, dy: e.deltaY, key: e.key,
        code: e.code, hover: hover});
    }
    ['mouseover', 'mousemove', 'mousedown', 'mouseup', 'click', 'contextmenu', 'wheel', 'keydown', 'keyup']
      .forEach(function (name) { document.addEventListener(name, keep, {capture: true, passive: true}); });
    function report() {
      return JSON.stringify({seen: seen, counts: counts, hover: box.matches(':hover'), hovered: hovered,
        dragged: dragged, focus: document.hasFocus(), visibility: document.visibilityState});
    }
    </script></body></html>
    """

// What the page and a new frame offer for capture, then getUserMedia for audio and for video. No label and no device id
// is read.
let capturePage = """
    <!doctype html>
    <html><head><meta charset="utf-8"></head><body>
    <script>
    function post(key, value) { window.webkit.messageHandlers.probe.postMessage({key: key, value: value}); }
    var frame = document.createElement('iframe');
    document.body.appendChild(frame);
    var inner = frame.contentWindow.navigator;
    post('types', {
      secure: window.isSecureContext,
      visibility: document.visibilityState,
      devices: typeof navigator.mediaDevices,
      getUserMedia: typeof navigator.mediaDevices?.getUserMedia,
      getDisplayMedia: typeof navigator.mediaDevices?.getDisplayMedia,
      frameDevices: typeof inner.mediaDevices,
      frameGetUserMedia: typeof inner.mediaDevices?.getUserMedia,
      frameGetDisplayMedia: typeof inner.mediaDevices?.getDisplayMedia
    });
    function ask(kind) {
      var request;
      try {
        request = navigator.mediaDevices.getUserMedia({[kind]: true});
      } catch (error) {
        return Promise.resolve(error.name);
      }
      return new Promise(function (resolve) {
        setTimeout(function () { resolve('open'); }, 5000);
        request.then(function (stream) {
          var track = stream.getTracks()[0];
          var word = track ? 'track ' + track.readyState : 'no track';
          stream.getTracks().forEach(function (each) { each.stop(); });
          resolve(word);
        }, function (error) {
          // WebKit names a missing device OverconstrainedError; these requests hold no constraint that could fail.
          var none = error.name === 'OverconstrainedError' || error.name === 'NotFoundError';
          resolve(none ? 'no device (' + error.name + ')' : error.name);
        });
      });
    }
    ask('audio').then(function (word) { post('audio', word); return ask('video'); })
      .then(function (word) { post('video', word); post('done', true); });
    </script></body></html>
    """

// The probe's own pages from the custom scheme; no page of the internet is opened.
final class ProbePages: NSObject, WKURLSchemeHandler {
    func webView(_ webView: WKWebView, start urlSchemeTask: any WKURLSchemeTask) {
        let pages = ["/input.html": inputPage, "/capture.html": capturePage]
        guard let url = urlSchemeTask.request.url, let text = pages[url.path],
            let response = HTTPURLResponse(
                url: url, statusCode: 200, httpVersion: "HTTP/1.1",
                headerFields: ["Content-Type": "text/html; charset=utf-8"])
        else {
            urlSchemeTask.didFailWithError(URLError(.fileDoesNotExist))
            return
        }
        urlSchemeTask.didReceive(response)
        urlSchemeTask.didReceive(Data(text.utf8))
        urlSchemeTask.didFinish()
    }

    func webView(_ webView: WKWebView, stop urlSchemeTask: any WKURLSchemeTask) {}
}

// The window a wallpaper must not have: it says it is key, so that WebKit treats its page as active, and never
// becomes the key window.
final class AnswersKeyWindow: NSWindow {
    override var isKeyWindow: Bool { true }
    override var canBecomeKey: Bool { false }
}

// A borderless window at the desktop level over the main display, which ignores the mouse.
@MainActor
func desktopWindow(answersKey: Bool) -> NSWindow {
    let frame = NSScreen.screens.first?.frame ?? NSRect(x: 0, y: 0, width: 1280, height: 720)
    let window: NSWindow =
        answersKey
        ? AnswersKeyWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
        : NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopWindow)))
    window.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
    window.ignoresMouseEvents = true
    window.setFrame(frame, display: true)
    return window
}

final class Box: @unchecked Sendable {
    var done = false
    var text = "no answer"
}

@MainActor
@discardableResult
func pumpUntil(_ seconds: Double, _ condition: () -> Bool) -> Bool {
    let deadline = Date(timeIntervalSinceNow: seconds)
    while !condition() {
        if Date() >= deadline {
            return false
        }
        pump(0.1)
    }
    return true
}

// The script's string result.
@MainActor
func evaluate(_ web: WKWebView, _ script: String) -> String {
    let box = Box()
    web.evaluateJavaScript(script) { result, error in
        if let error = error {
            box.text = "error: \(error.localizedDescription)"
        } else {
            box.text = (result as? String) ?? "not a string"
        }
        box.done = true
    }
    pumpUntil(5) { box.done }
    return box.text
}

// MARK: - page

// A context menu runs a loop of its own on the main thread, so it is noted and closed from a timer of that loop.
@MainActor
final class MenuWatch: NSObject {
    private(set) var began = 0
    private(set) var items = 0
    private(set) var onScreen = false
    private var menu: NSMenu?

    override init() {
        super.init()
        NotificationCenter.default.addObserver(
            self, selector: #selector(opened(_:)), name: NSMenu.didBeginTrackingNotification, object: nil)
    }

    @objc func opened(_ notification: Notification) {
        began += 1
        menu = notification.object as? NSMenu
        items = menu?.numberOfItems ?? 0
        let timer = Timer(timeInterval: 1, target: self, selector: #selector(dismiss), userInfo: nil, repeats: false)
        RunLoop.main.add(timer, forMode: .common)
    }

    @objc func dismiss() {
        let level = Int(CGWindowLevelForKey(.popUpMenuWindow))
        onScreen = onScreenWindows().contains { $0.pid == Int(getpid()) && $0.layer == level }
        menu?.cancelTracking()
    }
}

// The words of the events that reached the page as trusted, with hover and drag. "mousemove" is a move without a button,
// "dragmove" one with the left button of its own event.
func trustedWords(_ report: String) -> [String] {
    guard let data = report.data(using: .utf8), let facts = (try? JSONSerialization.jsonObject(with: data)) as? JSON
    else {
        return []
    }
    var words = ((facts["counts"] as? JSON) ?? [:]).keys.filter { !$0.hasSuffix(":untrusted") }
    if (facts["hovered"] as? Bool) == true {
        words.append("hover")
    }
    if (facts["dragged"] as? Bool) == true {
        words.append("drag")
    }
    return words.sorted()
}

@MainActor
func checkPage(_ report: Report, answersKey: Bool) {
    let configuration = WKWebViewConfiguration()
    configuration.websiteDataStore = .nonPersistent()
    configuration.setURLSchemeHandler(ProbePages(), forURLScheme: pageScheme)
    let window = desktopWindow(answersKey: answersKey)
    let size = window.frame.size
    let web = WKWebView(frame: NSRect(origin: .zero, size: size), configuration: configuration)
    let content = NSView(frame: NSRect(origin: .zero, size: size))
    content.addSubview(web)
    // The window has its class before the view enters it, so the view computes its activity state with it.
    window.contentView = content
    window.orderFrontRegardless()
    if let url = URL(string: pageOrigin + "/input.html") {
        _ = web.load(URLRequest(url: url))
    }
    pumpUntil(10) { !web.isLoading && evaluate(web, "typeof report") == "function" }
    pump(0.5)
    report.set("size", [Int(size.width), Int(size.height)])
    report.set("window_says_key", window.isKeyWindow)
    report.set("window_is_the_key_window", NSApplication.shared.keyWindow === window)

    // Points of the page from its top left, as points of the window from its bottom left.
    func at(_ x: CGFloat, _ y: CGFloat) -> NSPoint {
        NSPoint(x: x, y: size.height - y)
    }
    func mouse(_ type: NSEvent.EventType, _ point: NSPoint, clicks: Int = 0, pressure: Float = 0) -> NSEvent? {
        NSEvent.mouseEvent(
            with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: pressure)
    }
    func key(_ type: NSEvent.EventType, _ code: UInt16, _ characters: String, _ flags: NSEvent.ModifierFlags)
        -> NSEvent?
    {
        NSEvent.keyEvent(
            with: type, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: window.windowNumber, context: nil, characters: characters,
            charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code)
    }

    let simulate = NSSelectorFromString("_simulateMouseMove:")
    let simulated = web.responds(to: simulate)
    report.set("simulate_mouse_move", simulated)
    for point in [at(150, 150), at(200, 200)] {
        if let event = mouse(.mouseMoved, point) {
            if simulated {
                _ = web.perform(simulate, with: event)
            } else {
                web.mouseMoved(with: event)
            }
        }
        pump(0.4)
    }
    report.set("after_move", evaluate(web, "report()"))

    let spot = at(200, 200)
    if let down = mouse(.leftMouseDown, spot, clicks: 1, pressure: 1), let up = mouse(.leftMouseUp, spot, clicks: 1) {
        web.mouseDown(with: down)
        pump(0.1)
        web.mouseUp(with: up)
    }
    pump(0.6)
    if let down = mouse(.leftMouseDown, spot, clicks: 1, pressure: 1) {
        web.mouseDown(with: down)
    }
    pump(0.1)
    for point in [at(230, 220), at(260, 240)] {
        if let drag = mouse(.leftMouseDragged, point, clicks: 1, pressure: 1) {
            web.mouseDragged(with: drag)
        }
        pump(0.1)
    }
    if let up = mouse(.leftMouseUp, at(260, 240), clicks: 1) {
        web.mouseUp(with: up)
    }
    pump(0.5)

    // A scroll event has no NSEvent constructor. Without a window its location is read in screen points from the bottom
    // left, which are the window's points here, so CGEvent gets the same place from the top left.
    if let scroll = CGEvent(
        scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: -40, wheel2: 0, wheel3: 0)
    {
        let top = NSScreen.screens.first?.frame.height ?? size.height
        scroll.location = CGPoint(x: window.frame.origin.x + spot.x, y: top - (window.frame.origin.y + spot.y))
        if let event = NSEvent(cgEvent: scroll) {
            report.set("scroll_location", pointFacts(event.locationInWindow))
            web.scrollWheel(with: event)
        }
    }
    pump(0.6)

    report.set("first_responder", window.makeFirstResponder(web))
    pump(0.3)
    let arrow: NSEvent.ModifierFlags = [.function, .numericPad]
    for (code, characters, flags) in [(UInt16(0), "a", NSEvent.ModifierFlags()), (UInt16(123), "\u{F702}", arrow)] {
        if let down = key(.keyDown, code, characters, flags) {
            web.keyDown(with: down)
        }
        pump(0.1)
        if let up = key(.keyUp, code, characters, flags) {
            web.keyUp(with: up)
        }
        pump(0.4)
    }
    let before = evaluate(web, "report()")
    report.set("page", before)
    report.set("trusted", trustedWords(before))

    // Last, because a context menu may stay if it cannot be closed.
    let menus = MenuWatch()
    let own = onScreenWindows().filter { $0.pid == Int(getpid()) }.count
    if let right = mouse(.rightMouseDown, spot, clicks: 1, pressure: 1) {
        web.rightMouseDown(with: right)
    }
    pump(2.5)
    report.set("context_menus_begun", menus.began)
    report.set("context_menu_items", menus.items)
    report.set("context_menu_window", menus.onScreen)
    report.set("own_windows", [own, onScreenWindows().filter { $0.pid == Int(getpid()) }.count])
    let after = evaluate(web, "report()")
    report.set("page_after_right_click", after)
    report.set("trusted", trustedWords(after))
    report.set("has_focus", evaluate(web, "String(document.hasFocus())"))
    NotificationCenter.default.removeObserver(menus)
    window.orderOut(nil)
}

// MARK: - capture

// Answers the question WebKit asks a shell about a page's camera or microphone with a yes.
@MainActor
class CaptureDelegate: NSObject, WKUIDelegate {
    fileprivate(set) var mediaCalls: [Int] = []
    fileprivate(set) var displayCalls = 0

    func webView(
        _ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin,
        initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType,
        decisionHandler: @escaping @MainActor @Sendable (WKPermissionDecision) -> Void
    ) {
        mediaCalls.append(type.rawValue)
        decisionHandler(.grant)
    }
}

// The same with the private question about the screen, which is refused.
final class RefusingDelegate: CaptureDelegate {
    @objc(_webView:requestDisplayCapturePermissionForOrigin:initiatedByFrame:withSystemAudio:decisionHandler:)
    func refuseDisplay(
        _ webView: WKWebView, origin: WKSecurityOrigin, frame: WKFrameInfo, systemAudio: Bool,
        decisionHandler: @escaping (Int) -> Void
    ) {
        displayCalls += 1
        decisionHandler(0)
    }
}

// What the capture page posts.
@MainActor
final class Inbox: NSObject, WKScriptMessageHandler {
    private let report: Report
    private(set) var done = false

    init(report: Report) {
        self.report = report
        super.init()
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let body = message.body as? JSON, let key = body["key"] as? String else {
            return
        }
        report.set("page_\(key)", body["value"] ?? NSNull())
        if key == "done" {
            done = true
        }
    }
}

// Sets WebKit's private switch for screen capture to off through its own method, because a BOOL cannot go through
// perform. Looked up before use.
func switchScreenCaptureOff(_ preferences: WKPreferences) -> String {
    let setter = NSSelectorFromString("_setScreenCaptureEnabled:")
    typealias WriteFlag = @convention(c) (AnyObject, Selector, ObjCBool) -> Void
    guard preferences.responds(to: setter),
        let implementation = class_getMethodImplementation(type(of: preferences), setter)
    else {
        return "missing"
    }
    unsafeBitCast(implementation, to: WriteFlag.self)(preferences, setter, false)
    return "set"
}

@MainActor
func checkCapture(_ report: Report, switchedOff: Bool) {
    for (key, name) in [("microphone_text", "NSMicrophoneUsageDescription"), ("camera_text", "NSCameraUsageDescription")]
    {
        report.set(key, Bundle.main.object(forInfoDictionaryKey: name) != nil)
    }
    // Reading the state and looking for a device ask nobody.
    report.set("microphone_status", AVCaptureDevice.authorizationStatus(for: .audio).rawValue)
    report.set("camera_status", AVCaptureDevice.authorizationStatus(for: .video).rawValue)
    report.set("has_microphone", AVCaptureDevice.default(for: .audio) != nil)
    report.set("has_camera", AVCaptureDevice.default(for: .video) != nil)

    let configuration = WKWebViewConfiguration()
    configuration.websiteDataStore = .nonPersistent()
    configuration.setURLSchemeHandler(ProbePages(), forURLScheme: pageScheme)
    let inbox = Inbox(report: report)
    configuration.userContentController.add(inbox, name: "probe")
    if switchedOff {
        report.set("screen_switch", switchScreenCaptureOff(configuration.preferences))
    }
    let delegate: CaptureDelegate = switchedOff ? RefusingDelegate() : CaptureDelegate()
    let window = desktopWindow(answersKey: false)
    let web = WKWebView(frame: NSRect(origin: .zero, size: window.frame.size), configuration: configuration)
    web.uiDelegate = delegate
    // Whether WebKit can see the two methods at all.
    report.set(
        "media_responds",
        delegate.responds(
            to: NSSelectorFromString(
                "webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:")))
    report.set(
        "display_responds",
        delegate.responds(
            to: NSSelectorFromString(
                "_webView:requestDisplayCapturePermissionForOrigin:initiatedByFrame:withSystemAudio:decisionHandler:")))
    let content = NSView(frame: NSRect(origin: .zero, size: window.frame.size))
    content.addSubview(web)
    window.contentView = content
    window.orderFrontRegardless()
    if let url = URL(string: pageOrigin + "/capture.html") {
        _ = web.load(URLRequest(url: url))
    }
    let finished = pumpUntil(20) { inbox.done }
    report.set("page_finished", finished)
    report.set("media_delegate_calls", delegate.mediaCalls)
    report.set("display_delegate_calls", delegate.displayCalls)
    report.set("question", questionOwners())
    window.orderOut(nil)
}

// MARK: - languages

func checkLanguages(_ report: Report) {
    let key = "NSAudioCaptureUsageDescription"
    let preferred = Locale.preferredLanguages
    report.set("preferred_languages", preferred)
    report.set("localizations", Bundle.main.localizations)
    report.set("development_region", Bundle.main.developmentLocalization ?? "none")
    report.set("preferred_localizations", Bundle.main.preferredLocalizations)
    report.set("text_from_table", Bundle.main.localizedString(forKey: key, value: "missing", table: "InfoPlist"))
    report.set("text_from_info", (Bundle.main.object(forInfoDictionaryKey: key) as? String) ?? "missing")
    // What macOS would pick from a list of folders that holds a further name.
    var picks: JSON = [:]
    for name in ["no", "zh_CN", "zh-Hans-CN"] {
        picks[name] = [
            "beside_english": Bundle.preferredLocalizations(from: ["en", name], forPreferences: preferred),
            "beside_the_folders": Bundle.preferredLocalizations(
                from: ["en", "de", "zh-Hans", "nb", name], forPreferences: preferred),
        ]
    }
    report.set("further_names", picks)
}

// MARK: - pane

func checkPane(_ report: Report, pane: String) {
    report.set("pane", pane)
    // The titles of a System Settings that opened no pane of the address; "pane start" shows the one of this image.
    let startTitles = ["", "System Settings", "General", "Appearance"]
    // An address of this pane whose list was not found stays on the page above the lists.
    let above = "Privacy & Security"
    var windows: [SeenWindow] = []
    // The window is there before its pane, and that page may come before the list: up to 8 s more for the last title.
    for _ in 0..<16 {
        windows = onScreenWindows().filter { $0.owner == "System Settings" && $0.layer == 0 }
        if let name = windows.first?.name {
            let settled = pane == "start" ? !name.isEmpty : !startTitles.contains(name) && name != above
            if settled {
                break
            }
        }
        Thread.sleep(forTimeInterval: 0.5)
    }
    report.set("windows", windows.count)
    let title = windows.first?.name
    report.set("title", title ?? "not readable")
    report.set("start_page", title.map { startTitles.contains($0) } ?? false)
    report.set("privacy_page_only", title == above)
}

// MARK: - Main

func usage() -> Int32 {
    note("usage: round-d-input mouse <s>|keys <s>|focus <s>|post <words>|page plain|key|capture on|off")
    note("       |languages|pane <pane>  [--watch <s>] [--out <stem>]")
    return 2
}

// --out: the process id first, then the notes into the log beside it.
func redirect(to stem: String) {
    try? Data("\(getpid())\n".utf8).write(to: URL(fileURLWithPath: stem + ".pid"), options: .atomic)
    let log = open(stem + ".log", O_WRONLY | O_APPEND | O_CREAT, 0o644)
    if log >= 0 {
        dup2(log, 2)
        close(log)
    }
}

@MainActor
func run(_ raw: [String]) -> Int32 {
    var words: [String] = []
    var out: String?
    var watch: Double?
    var index = 1
    while index < raw.count {
        if raw[index] == "--out" && index + 1 < raw.count {
            out = raw[index + 1]
            index += 2
        } else if raw[index] == "--watch" && index + 1 < raw.count {
            watch = Double(raw[index + 1])
            index += 2
        } else {
            words.append(raw[index])
            index += 1
        }
    }
    if let stem = out {
        redirect(to: stem)
    }
    guard let check = words.first else {
        return usage()
    }
    let rest = Array(words.dropFirst())
    let report = Report(check: check, arguments: check == "post" ? ["\(rest.count) words"] : rest, out: out)
    // An app that macOS opened has to take part as an application.
    if out != nil {
        startApplication()
    }
    switch check {
    case "mouse", "keys", "focus":
        guard let seconds = rest.first.flatMap({ Int($0) }) else {
            return usage()
        }
        if out == nil {
            startApplication()
        }
        startWatchdog(report, seconds: watch ?? Double(seconds + 15))
        if check == "mouse" {
            checkMouse(report, seconds: seconds)
        } else if check == "keys" {
            checkKeys(report, seconds: seconds)
        } else {
            checkFocus(report, seconds: seconds)
        }
    case "post":
        startWatchdog(report, seconds: watch ?? waitsOf(rest) + 25)
        runPost(report, rest)
    case "page":
        guard let form = rest.first, form == "plain" || form == "key" else {
            return usage()
        }
        if out == nil {
            startApplication()
        }
        startWatchdog(report, seconds: watch ?? 35)
        checkPage(report, answersKey: form == "key")
    case "capture":
        guard let form = rest.first, form == "on" || form == "off" else {
            return usage()
        }
        if out == nil {
            startApplication()
        }
        startWatchdog(report, seconds: watch ?? 35)
        checkCapture(report, switchedOff: form == "off")
    case "languages":
        startWatchdog(report, seconds: watch ?? 20)
        checkLanguages(report)
    case "pane":
        guard let pane = rest.first else {
            return usage()
        }
        startWatchdog(report, seconds: watch ?? 15)
        checkPane(report, pane: pane)
    default:
        return usage()
    }
    report.emit(ok: true)
    return 0
}

let status = MainActor.assumeIsolated { run(CommandLine.arguments) }
exit(status)
