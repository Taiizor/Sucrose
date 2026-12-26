// RoundDAudio.swift: the throwaway probe of Round D for system sound, permissions and now playing (plan 06-52,
// 06-CONTEXT D-09, D-10, D-12, D-43 and D-62).
//
// It answers, on the GitHub-hosted macOS images, what a Core Audio process tap gives a program that is allowed, refused
// or was never asked. It is not product code, it is not built by Cargo and it is not a flag of any Sucrose binary. Only
// .github/workflows/macos-probe.yml compiles it (swiftc) and runs it: one process per check, each under a time limit,
// as a plain program and as the throwaway apps ProbeD.app and ProbeN.app.
//
//     round-d-audio devices                       every audio device and the default ones
//     round-d-audio responsible                   the responsible program of itself, of its parent and of a child
//     round-d-audio preflight <seconds>           what macOS answers about the permission, once a second
//     round-d-audio tap <seconds> [pid ...]       a tap of the whole Mac (with pids: of those processes), peak per second
//     round-d-audio look <seconds>                preflight and a tap without a device once a second, then "tap 3"
//     round-d-audio tone <file> <seconds> <gain>  a WAV file of 440 Hz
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

import AppKit
import CoreAudio
import CoreGraphics
import Darwin
import Foundation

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
        let start = DispatchTime.now().uptimeNanoseconds
        running = (name, start)
        note("call \(name)")
        writePartial()
        lock.unlock()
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
        let answer = preflight()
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
    report.set("preflight_before", preflight())
    report.set("default_output_before", defaultOutputName())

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
        report.set("default_output_after", defaultOutputName())
        report.set("preflight_after", preflight())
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
        var entry: JSON = ["s": second, "preflight": preflight()]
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

// MARK: - Main

func usage() -> Int32 {
    note("usage: round-d-audio devices|responsible|preflight <s>|tap <s> [pid ...]|look <s>|tone <file> <s> <gain>")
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
        let limit = watch ?? Double(seconds + 30)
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
    default:
        return usage()
    }
    report.emit(ok: true)
    return 0
}

let status = MainActor.assumeIsolated { run(CommandLine.arguments) }
exit(status)
