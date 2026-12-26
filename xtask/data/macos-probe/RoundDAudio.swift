// RoundDAudio.swift: the throwaway probe of Round D for system sound, permissions and now playing (plan 06-52,
// 06-CONTEXT D-09, D-10, D-12, D-43 and D-62).
//
// It answers, on the GitHub-hosted macOS images, what a Core Audio process tap gives a program that is allowed, refused
// or was never asked, which programs macOS lists as playing sound, and it is the player that the now playing adapter
// reads. It is not product code, it is not built by Cargo and it is not a flag of any Sucrose binary. Only
// .github/workflows/macos-probe.yml compiles it (swiftc) and runs it: one process per check, each under a time limit,
// as a plain program and as the throwaway apps ProbeD.app and ProbeN.app.
//
//     round-d-audio devices                       every audio device and the default ones
//     round-d-audio responsible                   the responsible program of itself, of its parent and of a child
//     round-d-audio preflight <seconds>           what macOS answers about the permission, once a second
//     round-d-audio tap <seconds> [pid ...]       a tap of the whole Mac (with pids: of those processes), peak per second
//     round-d-audio look <seconds>                preflight and a tap without a device once a second, then "tap 3"
//     round-d-audio tone <file> <seconds> <gain>  a WAV file of 440 Hz
//     round-d-audio processes                     the programs Core Audio lists, with who plays
//     round-d-audio player webkit|avplayer|paused <file> <seconds>   plays a file and lists who plays
//     round-d-audio nowplaying <seconds>          a player that publishes what it plays to macOS
//
// Options: "--out <stem>" for an app opened by macOS, which has neither a terminal nor the shell's variables: the process
// id goes to <stem>.pid first, the facts so far to <stem>.partial, the object to <stem>.json and the notes to
// <stem>.log. "--watch <seconds>" sets the time after which a check that has not ended is given up (45 s).
//
// Without "--out", each check prints exactly one JSON object on stdout (keys "check", "ok" and the facts) and notes on
// stderr, and writes every fact at once to the file named by ROUND_D_PARTIAL, so that a check that is killed or crashes
// leaves what it had. A check never waits for input. "ok" says that the check ran to its end, not that the answer is yes.
//
// No sample of any sound is printed or kept: only peaks, levels, counts and rates. No title of a window is read. The two
// functions Apple does not document (06-CONTEXT D-64 (2)) are looked up before use; a missing one is printed as
// "missing".

import AVFoundation
import AppKit
import CoreAudio
import CoreGraphics
import Darwin
import Foundation
import MediaPlayer
import WebKit

typealias JSON = [String: Any]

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

// An OSStatus as macOS's headers write it, when it is four printable characters.
func fourCC(_ value: UInt32) -> String {
    let bytes = [24, 16, 8, 0].map { UInt8((value >> UInt32($0)) & 0xff) }
    if bytes.allSatisfy({ $0 >= 32 && $0 < 127 }) {
        return String(decoding: bytes, as: UTF8.self)
    }
    return ""
}

// The facts of one check and the Core Audio calls it made. Used from the worker thread and from the watchdog.
final class Report: @unchecked Sendable {
    private let lock = NSLock()
    private var facts: JSON
    private var calls: [JSON] = []
    private var running: (name: String, since: UInt64)?
    private var printed = false
    private let out: String?
    private let partial: String?

    init(check: String, arguments: [String], out: String?) {
        self.out = out
        partial = out.map { $0 + ".partial" } ?? ProcessInfo.processInfo.environment["ROUND_D_PARTIAL"]
        facts = [
            "check": check, "program": "round-d-audio", "arguments": arguments, "pid": Int(getpid()),
            "bundle": Bundle.main.bundleIdentifier ?? "none",
        ]
    }

    // Both callers hold the lock.
    private func writePartial() {
        guard let partial = partial else {
            return
        }
        var copy = facts
        copy["calls"] = calls
        copy["ok"] = false
        copy["partial"] = true
        if let running = running {
            copy["running_call"] = running.name
        }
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

    // Runs one call, and keeps its name, its status and how long it took. A call that never returns stays "running".
    @discardableResult
    func call(_ name: String, _ body: () -> OSStatus) -> OSStatus {
        lock.lock()
        running = (name, DispatchTime.now().uptimeNanoseconds)
        note("call \(name)")
        writePartial()
        lock.unlock()
        // From here on: the note and the partial file belong to the probe and not to the call.
        let start = DispatchTime.now().uptimeNanoseconds
        let status = body()
        let milliseconds = Double(DispatchTime.now().uptimeNanoseconds - start) / 1_000_000
        lock.lock()
        running = nil
        calls.append([
            "call": name, "status": Int(status), "code": fourCC(UInt32(bitPattern: status)), "ms": milliseconds,
        ])
        note("call \(name): status \(status) after \(milliseconds) ms")
        writePartial()
        lock.unlock()
        return status
    }

    // The watchdog's end: the call that did not come back.
    func giveUp() {
        lock.lock()
        let stuck = running
        lock.unlock()
        set("watchdog", true)
        set("stuck_call", stuck?.name ?? "none")
        if let stuck = stuck {
            set("stuck_ms", Double(DispatchTime.now().uptimeNanoseconds - stuck.since) / 1_000_000)
        }
        emit(ok: false)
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
        if !calls.isEmpty {
            facts["calls"] = calls
        }
        if let out = out {
            try? jsonLine(facts).write(to: URL(fileURLWithPath: out + ".json"), options: .atomic)
        } else {
            FileHandle.standardOutput.write(jsonLine(facts))
        }
    }
}

final class Flag: @unchecked Sendable {
    private let lock = NSLock()
    private var raised = false

    var value: Bool {
        lock.lock()
        defer { lock.unlock() }
        return raised
    }

    func set() {
        lock.lock()
        raised = true
        lock.unlock()
    }
}

// MARK: - The application, the event loop and the two ways a check is watched

// Serves events for the given time: AppKit's when the program is an application, else the run loop.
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

// Whether a window of the program that shows macOS's permission questions is on screen. Only owner names are read.
func questionIsUp() -> Bool {
    let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [JSON]) ?? []
    return list.contains { ($0[kCGWindowOwnerName as String] as? String) == "UserNotificationCenter" }
}

// A check of Core Audio: the calls run on one worker thread, the main thread serves events, looks for a question window
// and ends the process when the check does not come back in time.
@MainActor
func supervise(_ report: Report, watch: Double, application: Bool, _ work: @escaping @Sendable () -> Void) {
    let done = Flag()
    report.set("question", false)
    let started = Date()
    Thread.detachNewThread {
        work()
        done.set()
    }
    var lastLook = Date.distantPast
    var asked = false
    while !done.value {
        if Date().timeIntervalSince(started) >= watch {
            note("watchdog: the check did not finish in \(watch) s")
            report.giveUp()
            _exit(3)
        }
        if application {
            pump(0.1)
        } else if !RunLoop.current.run(mode: .default, before: Date(timeIntervalSinceNow: 0.1)) {
            Thread.sleep(forTimeInterval: 0.1)
        }
        if !asked && Date().timeIntervalSince(lastLook) >= 0.5 {
            lastLook = Date()
            if questionIsUp() {
                asked = true
                report.set("question", true)
                report.set("question_after_s", Date().timeIntervalSince(started))
            }
        }
    }
}

// A check that needs the main thread for itself is watched from another one.
func startWatchdog(_ report: Report, seconds: Double) {
    Thread.detachNewThread {
        Thread.sleep(forTimeInterval: seconds)
        note("watchdog: the check did not finish in \(seconds) s")
        report.giveUp()
        _exit(3)
    }
}

// MARK: - The two functions Apple does not document

typealias PreflightFunction = @convention(c) (CFString, CFDictionary?) -> Int32
typealias ResponsibleFunction = @convention(c) (pid_t) -> pid_t

// What macOS answers about the system audio permission, without asking: 0 granted, 1 refused, else not known.
func preflight() -> Any {
    guard let library = dlopen("/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC", RTLD_NOW),
        let symbol = dlsym(library, "TCCAccessPreflight")
    else {
        return "missing"
    }
    let function = unsafeBitCast(symbol, to: PreflightFunction.self)
    return Int(function("kTCCServiceAudioCapture" as CFString, nil))
}

// The same as one of the report's calls, so that one that does not come back has a name.
func askPreflight(_ report: Report) -> Any {
    var answer: Any = "missing"
    report.call("TCCAccessPreflight") {
        answer = preflight()
        return noErr
    }
    return answer
}

// The process macOS holds responsible for a process, or nil when the function is missing.
func responsible(_ pid: pid_t) -> pid_t? {
    // RTLD_DEFAULT is the pointer -2; Swift does not import the macro.
    guard let symbol = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "responsibility_get_pid_responsible_for_pid")
    else {
        return nil
    }
    return unsafeBitCast(symbol, to: ResponsibleFunction.self)(pid)
}

func programPath(_ pid: pid_t) -> String? {
    var buffer = [UInt8](repeating: 0, count: 4096)
    let length = buffer.withUnsafeMutableBytes { proc_pidpath(pid, $0.baseAddress, UInt32($0.count)) }
    guard length > 0 else {
        return nil
    }
    return String(decoding: buffer.prefix(Int(length)), as: UTF8.self)
}

func parentOf(_ pid: pid_t) -> pid_t? {
    var info = kinfo_proc()
    var size = MemoryLayout<kinfo_proc>.stride
    var name: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, pid]
    let result = name.withUnsafeMutableBufferPointer { sysctl($0.baseAddress, u_int($0.count), &info, &size, nil, 0) }
    guard result == 0, size > 0 else {
        return nil
    }
    return info.kp_eproc.e_ppid
}

func descends(_ pid: pid_t, from root: pid_t) -> Bool {
    var current = pid
    for _ in 0..<32 {
        guard let parent = parentOf(current), parent > 0 else {
            return false
        }
        if parent == root {
            return true
        }
        current = parent
    }
    return false
}

// MARK: - Core Audio properties

func address(_ selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress(
        mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
}

var systemObject: AudioObjectID { AudioObjectID(kAudioObjectSystemObject) }

// Reads a property of a fixed size into value.
func readInto<T>(_ object: AudioObjectID, _ selector: AudioObjectPropertySelector, _ value: inout T) -> OSStatus {
    var property = address(selector)
    var size = UInt32(MemoryLayout<T>.size)
    return withUnsafeMutableBytes(of: &value) { bytes in
        AudioObjectGetPropertyData(object, &property, 0, nil, &size, bytes.baseAddress!)
    }
}

// A CFString property; the caller of Core Audio owns what it gets, so it is taken retained.
func readString(_ object: AudioObjectID, _ selector: AudioObjectPropertySelector) -> String? {
    var reference: Unmanaged<CFString>?
    guard readInto(object, selector, &reference) == noErr, let value = reference else {
        return nil
    }
    return value.takeRetainedValue() as String
}

func readObjects(_ object: AudioObjectID, _ selector: AudioObjectPropertySelector) -> (OSStatus, [AudioObjectID]) {
    var property = address(selector)
    var size: UInt32 = 0
    var status = AudioObjectGetPropertyDataSize(object, &property, 0, nil, &size)
    let stride = MemoryLayout<AudioObjectID>.stride
    guard status == noErr, Int(size) >= stride else {
        return (status, [])
    }
    var list = [AudioObjectID](repeating: 0, count: Int(size) / stride)
    status = list.withUnsafeMutableBytes { bytes in
        AudioObjectGetPropertyData(object, &property, 0, nil, &size, bytes.baseAddress!)
    }
    guard status == noErr else {
        return (status, [])
    }
    return (status, Array(list.prefix(Int(size) / stride)))
}

func defaultDevice(_ selector: AudioObjectPropertySelector) -> AudioObjectID {
    var device = AudioObjectID(0)
    return readInto(systemObject, selector, &device) == noErr ? device : 0
}

func defaultOutputName() -> String {
    let device = defaultDevice(kAudioHardwarePropertyDefaultOutputDevice)
    return device == 0 ? "none" : readString(device, kAudioObjectPropertyName) ?? "unnamed"
}

func askOutputName(_ report: Report) -> String {
    var name = "none"
    report.call("name of the default output") {
        name = defaultOutputName()
        return noErr
    }
    return name
}

// MARK: - devices, responsible, preflight

func checkDevices(_ report: Report) {
    var found: (OSStatus, [AudioObjectID]) = (0, [])
    report.call("kAudioHardwarePropertyDevices") {
        found = readObjects(systemObject, kAudioHardwarePropertyDevices)
        return found.0
    }
    report.set("count", found.1.count)
    var devices: [JSON] = []
    for device in found.1 {
        var rate: Float64 = 0
        var name = "unnamed"
        report.call("device \(device)") {
            name = readString(device, kAudioObjectPropertyName) ?? "unnamed"
            return readInto(device, kAudioDevicePropertyNominalSampleRate, &rate)
        }
        devices.append([
            "id": Int(device), "name": name, "rate": rate,
            "default_output": device == defaultDevice(kAudioHardwarePropertyDefaultOutputDevice),
            "default_input": device == defaultDevice(kAudioHardwarePropertyDefaultInputDevice),
        ])
        report.set("devices", devices)
    }
    report.set("devices", devices)
}

func processFacts(_ pid: pid_t) -> JSON {
    var facts: JSON = ["pid": Int(pid), "program": programPath(pid) ?? "unknown"]
    if let holder = responsible(pid) {
        facts["responsible"] = Int(holder)
        facts["responsible_program"] = programPath(holder) ?? "unknown"
    } else {
        facts["responsible"] = "missing"
    }
    return facts
}

func checkResponsible(_ report: Report) {
    report.set("self", processFacts(getpid()))
    report.set("parent", processFacts(getppid()))
    let child = Process()
    child.executableURL = URL(fileURLWithPath: "/bin/sleep")
    child.arguments = ["2"]
    do {
        try child.run()
        report.set("child", processFacts(child.processIdentifier))
        child.waitUntilExit()
    } catch {
        report.set("child", "did not start: \(error.localizedDescription)")
    }
}

func checkPreflight(_ report: Report, seconds: Int) {
    var answers: [JSON] = []
    var changes: [JSON] = []
    var last = ""
    for second in 0..<max(seconds, 1) {
        let answer = askPreflight(report)
        answers.append(["s": second, "answer": answer])
        report.set("answers", answers)
        if "\(answer)" != last {
            last = "\(answer)"
            changes.append(["s": second, "answer": answer])
            report.set("changes", changes)
        }
        if second + 1 < seconds {
            Thread.sleep(forTimeInterval: 1)
        }
    }
}

// MARK: - The tap

// What the IO block saw, per second since the device was started. Only levels are kept, never a sample.
final class Levels: @unchecked Sendable {
    private struct Second {
        var callbacks = 0
        var peak: Float = 0
        var squares = 0.0
        var samples = 0
        var channels: [Int] = []
    }

    private let lock = NSLock()
    private let floating: Bool
    private var start = DispatchTime.now().uptimeNanoseconds
    private var seconds: [Int: Second] = [:]

    init(floating: Bool) {
        self.floating = floating
    }

    func begin() {
        lock.lock()
        start = DispatchTime.now().uptimeNanoseconds
        lock.unlock()
    }

    func take(_ list: UnsafePointer<AudioBufferList>) {
        var peak: Float = 0
        var squares = 0.0
        var samples = 0
        var channels: [Int] = []
        for buffer in UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: list)) {
            channels.append(Int(buffer.mNumberChannels))
            guard floating, let data = buffer.mData else {
                continue
            }
            let count = Int(buffer.mDataByteSize) / MemoryLayout<Float>.size
            let values = data.assumingMemoryBound(to: Float.self)
            for index in 0..<count {
                let value = abs(values[index])
                if value > peak {
                    peak = value
                }
                squares += Double(value) * Double(value)
            }
            samples += count
        }
        lock.lock()
        defer { lock.unlock() }
        let number = Int((DispatchTime.now().uptimeNanoseconds - start) / 1_000_000_000)
        var second = seconds[number] ?? Second()
        second.callbacks += 1
        second.peak = max(second.peak, peak)
        second.squares += squares
        second.samples += samples
        second.channels = channels
        seconds[number] = second
    }

    // The levels per second, the number of callbacks and the highest peak.
    func summary() -> (seconds: [JSON], callbacks: Int, peak: Double) {
        lock.lock()
        defer { lock.unlock() }
        let list = seconds.keys.sorted().map { number -> JSON in
            let second = seconds[number]!
            let rms = second.samples > 0 ? (second.squares / Double(second.samples)).squareRoot() : 0
            return [
                "s": number, "callbacks": second.callbacks, "peak": Double(second.peak), "rms": rms,
                "channels": second.channels,
            ]
        }
        let callbacks = seconds.values.reduce(0) { $0 + $1.callbacks }
        let peak = seconds.values.reduce(Float(0)) { max($0, $1.peak) }
        return (list, callbacks, Double(peak))
    }
}

// A private, unmuted tap: of the whole Mac with nothing excluded, or a stereo mixdown of the given process objects.
func makeDescription(_ objects: [AudioObjectID]?) -> CATapDescription {
    let description: CATapDescription
    if let objects = objects {
        description = CATapDescription(stereoMixdownOfProcesses: objects)
    } else {
        description = CATapDescription(stereoGlobalTapButExcludeProcesses: [])
    }
    description.name = "Sucrose probe tap"
    description.isPrivate = true
    description.muteBehavior = .unmuted
    return description
}

// The public way Chromium takes to learn about a refusal: read the tap's own description and write it back.
func writeBack(_ report: Report, _ tap: AudioObjectID) -> JSON {
    var reference: Unmanaged<CATapDescription>?
    let read = report.call("kAudioTapPropertyDescription get") {
        readInto(tap, kAudioTapPropertyDescription, &reference)
    }
    guard read == noErr, let value = reference else {
        return ["get": Int(read), "set": "not tried"]
    }
    let description = value.takeRetainedValue()
    let written = report.call("kAudioTapPropertyDescription set") {
        var property = address(kAudioTapPropertyDescription)
        let passed = Unmanaged.passUnretained(description)
        return withUnsafePointer(to: passed) { pointer in
            AudioObjectSetPropertyData(
                tap, &property, 0, nil, UInt32(MemoryLayout<Unmanaged<CATapDescription>>.size), pointer)
        }
    }
    withExtendedLifetime(description) {}
    return ["get": Int(read), "set": Int(written)]
}

// Tap, private aggregate device made of the tap alone (auto start off), IO block, start, listen, take down again.
func runTap(_ report: Report, seconds: Double, pids: [pid_t]) {
    report.set("preflight_before", askPreflight(report))
    report.set("default_output_before", askOutputName(report))

    var objects: [AudioObjectID]?
    if !pids.isEmpty {
        var found: [AudioObjectID] = []
        for pid in pids {
            var wanted = pid
            var object = AudioObjectID(0)
            report.call("kAudioHardwarePropertyTranslatePIDToProcessObject") {
                var property = address(kAudioHardwarePropertyTranslatePIDToProcessObject)
                var size = UInt32(MemoryLayout<AudioObjectID>.size)
                return AudioObjectGetPropertyData(
                    systemObject, &property, UInt32(MemoryLayout<pid_t>.size), &wanted, &size, &object)
            }
            found.append(object)
        }
        report.set("process_objects", found.map { Int($0) })
        objects = found
    }

    let description = makeDescription(objects)
    var tap = AudioObjectID(0)
    var aggregate = AudioObjectID(0)
    var procedure: AudioDeviceIOProcID?
    let created = report.call("AudioHardwareCreateProcessTap") { AudioHardwareCreateProcessTap(description, &tap) }
    defer {
        if let procedure = procedure {
            report.call("AudioDeviceDestroyIOProcID") { AudioDeviceDestroyIOProcID(aggregate, procedure) }
        }
        if aggregate != 0 {
            report.call("AudioHardwareDestroyAggregateDevice") { AudioHardwareDestroyAggregateDevice(aggregate) }
        }
        if tap != 0 {
            report.call("AudioHardwareDestroyProcessTap") { AudioHardwareDestroyProcessTap(tap) }
        }
        report.set("default_output_after", askOutputName(report))
        report.set("preflight_after", askPreflight(report))
    }
    guard created == noErr, tap != 0 else {
        return
    }

    var format = AudioStreamBasicDescription()
    report.call("kAudioTapPropertyFormat") { readInto(tap, kAudioTapPropertyFormat, &format) }
    let floating = format.mFormatFlags & kAudioFormatFlagIsFloat != 0 && format.mBitsPerChannel == 32
    let formatFacts: JSON = [
        "rate": format.mSampleRate, "channels": Int(format.mChannelsPerFrame), "bits": Int(format.mBitsPerChannel),
        "flags": Int(format.mFormatFlags), "id": fourCC(format.mFormatID), "float32": floating,
    ]
    report.set("tap_format", formatFacts)
    report.set("writeback", writeBack(report, tap))

    let dictionary: [String: Any] = [
        kAudioAggregateDeviceNameKey: "Sucrose probe",
        kAudioAggregateDeviceUIDKey: UUID().uuidString,
        kAudioAggregateDeviceIsPrivateKey: 1,
        kAudioAggregateDeviceTapAutoStartKey: 0,
        kAudioAggregateDeviceTapListKey: [
            [kAudioSubTapUIDKey: description.uuid.uuidString, kAudioSubTapDriftCompensationKey: 1] as [String: Any]
        ],
    ]
    let made = report.call("AudioHardwareCreateAggregateDevice") {
        AudioHardwareCreateAggregateDevice(dictionary as CFDictionary, &aggregate)
    }
    guard made == noErr, aggregate != 0 else {
        return
    }
    var rate: Float64 = 0
    report.call("kAudioDevicePropertyNominalSampleRate") {
        readInto(aggregate, kAudioDevicePropertyNominalSampleRate, &rate)
    }
    report.set("tap_rate", format.mSampleRate)
    report.set("device_rate", rate)

    let levels = Levels(floating: floating)
    let queue = DispatchQueue(label: "dev.sucrose.probe.tap")
    let added = report.call("AudioDeviceCreateIOProcIDWithBlock") {
        AudioDeviceCreateIOProcIDWithBlock(&procedure, aggregate, queue) { _, input, _, _, _ in
            levels.take(input)
        }
    }
    guard added == noErr, procedure != nil else {
        return
    }
    levels.begin()
    let started = report.call("AudioDeviceStart") { AudioDeviceStart(aggregate, procedure) }
    guard started == noErr else {
        return
    }
    var waited = 0.0
    while waited < seconds {
        Thread.sleep(forTimeInterval: min(1, seconds - waited))
        waited += 1
        let so = levels.summary()
        report.set("seconds", so.seconds)
        report.set("callbacks", so.callbacks)
        report.set("peak", so.peak)
        report.set("peak_thousandths", Int((so.peak * 1000).rounded()))
    }
    report.call("AudioDeviceStop") { AudioDeviceStop(aggregate, procedure) }
}

// Once a second in one process: the preflight answer, then a tap that is made, written back and destroyed without a
// device. At the end the whole tap in the same process, so that a process that was refused first is heard or not.
func checkLook(_ report: Report, seconds: Int) {
    var looks: [JSON] = []
    for second in 0..<seconds {
        let start = Date()
        var entry: JSON = ["s": second, "preflight": askPreflight(report)]
        let description = makeDescription(nil)
        var tap = AudioObjectID(0)
        let created = report.call("AudioHardwareCreateProcessTap") { AudioHardwareCreateProcessTap(description, &tap) }
        entry["create"] = Int(created)
        if created == noErr && tap != 0 {
            entry["writeback"] = writeBack(report, tap)
            entry["destroy"] = Int(
                report.call("AudioHardwareDestroyProcessTap") { AudioHardwareDestroyProcessTap(tap) })
        }
        looks.append(entry)
        report.set("looks", looks)
        let rest = 1 - Date().timeIntervalSince(start)
        if rest > 0 {
            Thread.sleep(forTimeInterval: rest)
        }
    }
    runTap(report, seconds: 3, pids: [])
}

// MARK: - tone

// A stereo 16-bit WAV file of 440 Hz at 48 kHz, so that nothing has to be downloaded.
func writeTone(_ path: String, seconds: Double, gain: Double) throws -> Int {
    let rate = 48_000
    let frames = Int(Double(rate) * seconds)
    var data = Data()
    func append32(_ value: Int) {
        withUnsafeBytes(of: UInt32(value).littleEndian) { data.append(contentsOf: $0) }
    }
    func append16(_ value: Int) {
        withUnsafeBytes(of: UInt16(value).littleEndian) { data.append(contentsOf: $0) }
    }
    data.append(contentsOf: Array("RIFF".utf8))
    append32(36 + frames * 4)
    data.append(contentsOf: Array("WAVEfmt ".utf8))
    append32(16)
    append16(1)
    append16(2)
    append32(rate)
    append32(rate * 4)
    append16(4)
    append16(16)
    data.append(contentsOf: Array("data".utf8))
    append32(frames * 4)
    var samples = [Int16](repeating: 0, count: frames * 2)
    for frame in 0..<frames {
        let value = sin(2 * Double.pi * 440 * Double(frame) / Double(rate)) * gain * 32767
        let sample = Int16(value.rounded()).littleEndian
        samples[frame * 2] = sample
        samples[frame * 2 + 1] = sample
    }
    samples.withUnsafeBytes { data.append(contentsOf: $0) }
    try data.write(to: URL(fileURLWithPath: path), options: .atomic)
    return data.count
}

// MARK: - Which programs play

// Every process object Core Audio knows: pid, program, bundle id, whether its output runs, parent and responsible pid.
func audioProcesses(_ report: Report) -> [JSON] {
    var found: (OSStatus, [AudioObjectID]) = (0, [])
    found = readObjects(systemObject, kAudioHardwarePropertyProcessObjectList)
    if found.0 != noErr {
        report.set("list_status", Int(found.0))
    }
    return found.1.map { object -> JSON in
        var pid = pid_t(0)
        let pidStatus = readInto(object, kAudioProcessPropertyPID, &pid)
        var output: UInt32 = 0
        let outputStatus = readInto(object, kAudioProcessPropertyIsRunningOutput, &output)
        var entry: JSON = [
            "pid": Int(pid),
            "bundle": readString(object, kAudioProcessPropertyBundleID) ?? "none",
            "running_output": Int(output),
        ]
        if pidStatus != noErr || outputStatus != noErr {
            entry["status"] = [Int(pidStatus), Int(outputStatus)]
        }
        if pid > 0 {
            entry["program"] = (programPath(pid).map { ($0 as NSString).lastPathComponent }) ?? "unknown"
            entry["parent"] = parentOf(pid).map { Int($0) } ?? -1
            entry["responsible"] = responsible(pid).map { Int($0) } ?? -1
        }
        return entry
    }
}

func checkProcesses(_ report: Report) {
    let start = DispatchTime.now().uptimeNanoseconds
    var list: [JSON] = []
    report.call("kAudioHardwarePropertyProcessObjectList") {
        list = audioProcesses(report)
        return noErr
    }
    report.set("read_ms", Double(DispatchTime.now().uptimeNanoseconds - start) / 1_000_000)
    report.set("count", list.count)
    report.set("running", list.filter { ($0["running_output"] as? Int) == 1 })
    report.set("processes", list)
    report.set("preflight", askPreflight(report))
}

// How a listed process stands to the player.
func relation(_ entry: JSON, own: pid_t, holder: pid_t?) -> String {
    let pid = pid_t((entry["pid"] as? Int) ?? 0)
    if pid == own {
        return "self"
    }
    if pid > 0 && descends(pid, from: own) {
        return "child"
    }
    if let holder = holder, (entry["responsible"] as? Int) == Int(holder) {
        return "responsible"
    }
    return "neither"
}

@MainActor
func startWebPlayer(_ report: Report, file: String) -> (NSWindow, WKWebView)? {
    let folder = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("round-d-player-\(getpid())")
    let page = folder.appendingPathComponent("page.html")
    let html = """
        <!doctype html><meta charset="utf-8"><title>Probe page</title>
        <audio id="sound" src="sound.wav" autoplay loop></audio>
        <script>document.getElementById("sound").play().catch(function (e) { document.title = "refused " + e.name; });</script>
        """
    do {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try FileManager.default.copyItem(
            at: URL(fileURLWithPath: file), to: folder.appendingPathComponent("sound.wav"))
        try html.write(to: page, atomically: true, encoding: .utf8)
    } catch {
        report.set("page_error", error.localizedDescription)
        return nil
    }
    let configuration = WKWebViewConfiguration()
    configuration.mediaTypesRequiringUserActionForPlayback = []
    let frame = NSRect(x: 0, y: 0, width: 320, height: 240)
    let window = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopWindow)))
    window.ignoresMouseEvents = true
    let web = WKWebView(frame: frame, configuration: configuration)
    window.contentView = web
    window.orderFrontRegardless()
    _ = web.loadFileURL(page, allowingReadAccessTo: folder)
    return (window, web)
}

// What the page's audio element says: whether it is paused, its position, and the page's title.
@MainActor
func pageState(_ web: WKWebView) -> String {
    let answer = Box()
    web.evaluateJavaScript(
        "var a = document.getElementById('sound'); a ? document.title + ' paused=' + a.paused + ' at=' + a.currentTime.toFixed(1) : 'no element'"
    ) { result, error in
        answer.text = (result as? String) ?? "no answer: \(error?.localizedDescription ?? "nothing")"
    }
    let deadline = Date(timeIntervalSinceNow: 1)
    while answer.text == nil && Date() < deadline {
        pump(0.05)
    }
    return answer.text ?? "no answer in 1 s"
}

final class Box: @unchecked Sendable {
    var text: String?
}

// Plays the file for the given seconds and lists, once a second, the processes whose output runs.
@MainActor
func checkPlayer(_ report: Report, kind: String, file: String, seconds: Int) {
    let own = getpid()
    let holder = responsible(own)
    report.set("kind", kind)
    report.set("own_pid", Int(own))
    report.set("own_responsible", holder.map { Int($0) } ?? -1)
    report.set("own_responsible_program", holder.flatMap { programPath($0) } ?? "unknown")
    let before = Set(
        audioProcesses(report).filter { ($0["running_output"] as? Int) == 1 }.compactMap { $0["pid"] as? Int })
    report.set("running_before", before.sorted())

    var web: (NSWindow, WKWebView)?
    var player: AVPlayer?
    if kind == "webkit" {
        web = startWebPlayer(report, file: file)
    } else {
        let made = AVPlayer(url: URL(fileURLWithPath: file))
        made.play()
        player = made
    }

    // The pause comes after the list of second 2, so both seconds before it show what carries the sound.
    let pausedAt = 2
    var ticks: [JSON] = []
    var carriers: [Int: JSON] = [:]
    var gone: Int?
    for second in 1...max(seconds, 1) {
        pump(1.0)
        let list = audioProcesses(report)
        var running: [JSON] = []
        var mine: Any = NSNull()
        for var entry in list {
            entry["relation"] = relation(entry, own: own, holder: holder)
            let pid = (entry["pid"] as? Int) ?? 0
            if pid == Int(own) {
                mine = entry
            }
            if (entry["running_output"] as? Int) == 1 {
                running.append(entry)
                // While it pauses nothing new is a carrier: only what ran while the file played counts.
                if !before.contains(pid) && !(kind == "paused" && second > pausedAt) {
                    carriers[pid] = entry
                }
            }
        }
        var tick: JSON = ["s": second, "running": running, "own": mine]
        if let web = web {
            tick["page"] = pageState(web.1)
        }
        if let player = player {
            tick["player_s"] = player.currentTime().seconds
            tick["player_rate"] = Double(player.rate)
        }
        ticks.append(tick)
        report.set("seconds", ticks)
        report.set("carriers", carriers.keys.sorted().map { carriers[$0]! })
        if kind == "paused" && second > pausedAt && gone == nil && !carriers.isEmpty
            && !running.contains(where: { carriers[($0["pid"] as? Int) ?? 0] != nil })
        {
            gone = second - pausedAt
        }
        if kind == "paused" && second == pausedAt {
            player?.pause()
            report.set("paused_at_s", second)
        }
    }
    if kind == "paused" {
        if carriers.isEmpty {
            report.set("flag_gone_after_pause_s", "nothing ran before the pause")
        } else if let gone = gone {
            report.set("flag_gone_after_pause_s", gone)
        } else {
            report.set("flag_gone_after_pause_s", "stays")
        }
    }
    player?.pause()
    web?.0.orderOut(nil)
    try? FileManager.default.removeItem(
        atPath: NSTemporaryDirectory() + "round-d-player-\(getpid())")
}

// MARK: - The player the now playing adapter reads

// Made outside the main actor: MediaPlayer calls both handlers on threads of its own.
func probeArtwork() -> MPMediaItemArtwork {
    let size = NSSize(width: 64, height: 64)
    let image = NSImage(size: size, flipped: false) { rect in
        NSColor.systemOrange.setFill()
        rect.fill()
        return true
    }
    return MPMediaItemArtwork(boundsSize: size) { _ in image }
}

// AVPlayer belongs to the main actor, so a handler hands its call to the main queue.
func answerCommands(_ player: AVPlayer) {
    let commands = MPRemoteCommandCenter.shared()
    _ = commands.playCommand.addTarget { _ in
        DispatchQueue.main.async { player.play() }
        return .success
    }
    _ = commands.pauseCommand.addTarget { _ in
        DispatchQueue.main.async { player.pause() }
        return .success
    }
}

// An application that plays a tone and publishes it as the adapter's test client does (NowPlayingTest.m), without a
// service identifier: the adapter leaves out what carries its test client's.
@MainActor
func checkNowPlaying(_ report: Report, seconds: Int) {
    let tone = NSTemporaryDirectory() + "round-d-nowplaying-\(getpid()).wav"
    defer { try? FileManager.default.removeItem(atPath: tone) }
    do {
        _ = try writeTone(tone, seconds: Double(seconds + 5), gain: 0.2)
    } catch {
        report.set("tone_error", error.localizedDescription)
        return
    }
    let player = AVPlayer(url: URL(fileURLWithPath: tone))
    answerCommands(player)
    player.play()
    let center = MPNowPlayingInfoCenter.default()
    let info: [String: Any] = [
        MPMediaItemPropertyTitle: "Probe",
        MPMediaItemPropertyAlbumTitle: "Probe album",
        MPMediaItemPropertyArtist: "Probe artist",
        MPMediaItemPropertyPlaybackDuration: Double(seconds + 5),
        MPNowPlayingInfoPropertyElapsedPlaybackTime: 0.0,
        MPNowPlayingInfoPropertyCurrentPlaybackDate: Date(),
        MPNowPlayingInfoPropertyPlaybackRate: 1.0,
        MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
        MPMediaItemPropertyArtwork: probeArtwork(),
    ]
    center.playbackState = .playing
    center.nowPlayingInfo = info
    report.set("published", "Probe")
    report.set("playback_state", Int(center.playbackState.rawValue))
    pump(Double(seconds))
    report.set("player_s", player.currentTime().seconds)
    report.set("player_rate", Double(player.rate))
    report.set("keys", (center.nowPlayingInfo ?? [:]).keys.sorted())
    center.playbackState = .stopped
    center.nowPlayingInfo = nil
    player.pause()
    pump(0.5)
}

// MARK: - Main

func usage() -> Int32 {
    note("usage: round-d-audio devices|responsible|preflight <s>|tap <s> [pid ...]|look <s>|tone <file> <s> <gain>")
    note("       |processes|player webkit|avplayer|paused <file> <s>|nowplaying <s>  [--watch <s>] [--out <stem>]")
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
    let report = Report(check: check, arguments: rest, out: out)
    let application = out != nil
    if application {
        startApplication()
    }
    switch check {
    case "devices":
        supervise(report, watch: watch ?? 15, application: application) { checkDevices(report) }
    case "responsible":
        supervise(report, watch: watch ?? 30, application: application) { checkResponsible(report) }
    case "preflight":
        guard let seconds = rest.first.flatMap({ Int($0) }) else {
            return usage()
        }
        // Before the workflow's own limits (15 s for one second, 40 s for twenty), so that the call that hangs is named.
        let limit = watch ?? Double(seconds + 10)
        supervise(report, watch: limit, application: application) { checkPreflight(report, seconds: seconds) }
    case "tap":
        guard let seconds = rest.first.flatMap({ Double($0) }) else {
            return usage()
        }
        let pids = rest.dropFirst().compactMap { pid_t($0) }
        supervise(report, watch: watch ?? 45, application: application) {
            runTap(report, seconds: seconds, pids: pids)
        }
    case "look":
        guard let seconds = rest.first.flatMap({ Int($0) }) else {
            return usage()
        }
        supervise(report, watch: watch ?? 45, application: application) { checkLook(report, seconds: seconds) }
    case "tone":
        guard rest.count == 3, let seconds = Double(rest[1]), let gain = Double(rest[2]) else {
            return usage()
        }
        startWatchdog(report, seconds: watch ?? 45)
        do {
            let bytes = try writeTone(rest[0], seconds: seconds, gain: gain)
            report.set("bytes", bytes)
        } catch {
            report.set("error", error.localizedDescription)
        }
    case "processes":
        supervise(report, watch: watch ?? 20, application: application) { checkProcesses(report) }
    case "player":
        guard rest.count == 3, ["webkit", "avplayer", "paused"].contains(rest[0]), let seconds = Int(rest[2]) else {
            return usage()
        }
        if !application {
            startApplication()
        }
        startWatchdog(report, seconds: watch ?? Double(seconds + 25))
        checkPlayer(report, kind: rest[0], file: rest[1], seconds: seconds)
    case "nowplaying":
        guard let seconds = rest.first.flatMap({ Int($0) }) else {
            return usage()
        }
        if !application {
            startApplication()
        }
        startWatchdog(report, seconds: watch ?? Double(seconds + 20))
        checkNowPlaying(report, seconds: seconds)
    default:
        return usage()
    }
    report.emit(ok: true)
    return 0
}

let status = MainActor.assumeIsolated { run(CommandLine.arguments) }
exit(status)
