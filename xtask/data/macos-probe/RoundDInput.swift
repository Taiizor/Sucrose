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
//                                      from the top left of the main display, "mid", "end" (with +n or -n) or "here"
//     round-d-input keys <seconds>     what listen-only event taps receive, before and after the permission
//     round-d-input focus <seconds>    what Accessibility says about the Finder's focused window and element
//
// Options and output are those of RoundDAudio.swift: "--out <stem>" for an app opened by macOS (<stem>.pid, .partial,
// .json and .log), "--watch <seconds>" for the time after which a check that has not ended is given up. Without "--out"
// each check prints exactly one JSON object on stdout and notes on stderr, and writes every fact at once to the file
// named by ROUND_D_PARTIAL. A check never waits for input. "ok" says that the check ran to its end, not that the answer
// is yes.
//
// Nothing typed is recorded: the tap of "keys" gets every key event of the hosted session, but only an event that carries
// the mark of this program's own poster is read and printed; of all others the number only.

import AppKit
import ApplicationServices
import CoreGraphics
import Darwin
import Foundation
import IOKit.hidsystem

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
        perSecond.append(["second": second, "epoch": epoch(), "counts": tally.thisSecond])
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

// One coordinate word: a number, "mid" or "end" with an optional +n or -n, or "here".
func coordinate(_ word: String, length: CGFloat, here: CGFloat) -> CGFloat? {
    if word == "here" {
        return here
    }
    for (prefix, base) in [("mid", length / 2), ("end", length)] where word.hasPrefix(prefix) {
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

// Role and subrole of what an application's attribute names, with the AXError of each call. No title is read.
func focusedFacts(_ application: AXUIElement, _ name: String) -> JSON {
    let (error, value) = attribute(application, name)
    var facts: JSON = ["error": Int(error.rawValue)]
    guard error == .success, let found = value, CFGetTypeID(found) == AXUIElementGetTypeID() else {
        return facts
    }
    let element = found as! AXUIElement
    AXUIElementSetMessagingTimeout(element, 1)
    for (key, part) in [("role", "AXRole"), ("subrole", "AXSubrole")] {
        let (partError, partValue) = attribute(element, part)
        facts[key] = (partValue as? String) ?? "error \(partError.rawValue)"
    }
    return facts
}

@MainActor
func checkFocus(_ report: Report, seconds: Int) {
    report.set("trusted_before", AXIsProcessTrusted())
    var rows: [JSON] = []
    for second in 1...max(seconds, 1) {
        var row: JSON = [
            "second": second, "epoch": epoch(), "trusted": AXIsProcessTrusted(),
            "front": NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "none",
        ]
        if let finder = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.finder").first {
            let application = AXUIElementCreateApplication(finder.processIdentifier)
            AXUIElementSetMessagingTimeout(application, 1)
            row["window"] = focusedFacts(application, "AXFocusedWindow")
            row["element"] = focusedFacts(application, "AXFocusedUIElement")
        } else {
            row["finder"] = "not running"
        }
        rows.append(row)
        report.set("rows", rows)
        pump(1)
    }
}

// MARK: - Main

func usage() -> Int32 {
    note("usage: round-d-input mouse <s>|keys <s>|focus <s>|post <words>")
    note("       [--watch <s>] [--out <stem>]")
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
    default:
        return usage()
    }
    report.emit(ok: true)
    return 0
}

let status = MainActor.assumeIsolated { run(CommandLine.arguments) }
exit(status)
