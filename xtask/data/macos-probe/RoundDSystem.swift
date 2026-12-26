// RoundDSystem.swift: the throwaway probe of Round D for the sources of the system data (plan 06-54, 06-CONTEXT D-10,
// D-14, D-17 and D-46): each source is read the way the app is planned to read it, so that the job can print Apple's
// own tool beside it.
//
// It is not product code, it is not built by Cargo and it is not a flag of any Sucrose binary. Only
// .github/workflows/macos-probe.yml compiles it (swiftc) and runs it on a GitHub-hosted macOS image: one process per
// check, each under a time limit. It needs no permission row and changes nothing.
//
//     round-d-system zone <seconds>    localtime_r once a second, while the job changes the time zone
//     round-d-system memory            hw.memsize, the page counters, the used figure and the swap
//     round-d-system processor         name, counts and the load of each core between two samples
//     round-d-system gpu               the Metal devices and the IOAccelerator statistics
//     round-d-system network           interface counters by two routes, the interface names and the primary one
//     round-d-system ping <address>    one unprivileged ICMP echo to an IPv4 address
//     round-d-system storage           mounted volumes, their capacity and the disk counters
//     round-d-system power             the keys of the power source dictionaries
//     round-d-system firmware          model and firmware values of the registry and the device tree
//     round-d-system processes         how many processes can be listed and named
//     round-d-system tcp <port>        the TCP table of net.inet.tcp.pcblist_n
//
// What is printed goes into a public artifact. No serial number, no UUID and no hardware address is printed: of the
// firmware tree only the values of the list shownValues appear as text, every other value as its length. Of the
// process list only counts and the names of Apple's own tools appear, of the TCP table only ports and states.
//
// Each check prints exactly one JSON object on stdout and notes on stderr, and writes every fact at once to the file
// named by ROUND_D_PARTIAL. "ok" says that the check ran to its end, not that the answer is yes.

import Darwin
import Foundation
import IOKit
import IOKit.ps
import Metal
import SystemConfiguration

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

// The facts of one check. Used from the main thread and from the watchdog.
final class Report: @unchecked Sendable {
    private let lock = NSLock()
    private var facts: JSON
    private var printed = false
    private let partial = ProcessInfo.processInfo.environment["ROUND_D_PARTIAL"]

    init(check: String, arguments: [String]) {
        facts = ["check": check, "program": "round-d-system", "arguments": arguments, "pid": Int(getpid())]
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
        FileHandle.standardOutput.write(jsonLine(facts))
    }
}

// A call that hangs (a dead volume, a service that does not answer) must not hide what was read before it.
func startWatchdog(_ report: Report, seconds: Double) {
    Thread.detachNewThread {
        Thread.sleep(forTimeInterval: seconds)
        note("watchdog: the check did not finish in \(seconds) s")
        report.set("watchdog", true)
        report.emit(ok: false)
        _exit(3)
    }
}

// MARK: - Small readers

func milliseconds(since start: UInt64) -> Double {
    let elapsed = DispatchTime.now().uptimeNanoseconds - start
    return (Double(elapsed) / 1000).rounded() / 1000
}

// The text of a byte buffer up to its first NUL.
func text(_ bytes: [UInt8]) -> String {
    String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
}

// The text of a fixed C character array, which Swift imports as a tuple.
func fixedText<T>(_ value: T) -> String {
    withUnsafeBytes(of: value) { raw in String(decoding: raw.prefix { $0 != 0 }, as: UTF8.self) }
}

// A little-endian number of a kernel buffer.
func number(_ bytes: [UInt8], _ offset: Int, _ count: Int) -> UInt64 {
    var value: UInt64 = 0
    for index in 0..<count {
        value |= UInt64(bytes[offset + index]) << UInt64(8 * index)
    }
    return value
}

func sysctlText(_ name: String) -> String? {
    var size = 0
    guard sysctlbyname(name, nil, &size, nil, 0) == 0, size > 0 else {
        return nil
    }
    var buffer = [UInt8](repeating: 0, count: size)
    guard sysctlbyname(name, &buffer, &size, nil, 0) == 0 else {
        return nil
    }
    return text(buffer)
}

// A sysctl of 4 or 8 bytes.
func sysctlNumber(_ name: String) -> Int? {
    var buffer = [UInt8](repeating: 0, count: 8)
    var size = buffer.count
    guard sysctlbyname(name, &buffer, &size, nil, 0) == 0, size == 4 || size == 8 else {
        return nil
    }
    return Int(truncatingIfNeeded: number(buffer, 0, size))
}

// A sysctl by number. The table can grow between the two calls, so the second one has room to spare.
func sysctlBytes(_ name: [Int32]) -> [UInt8]? {
    var mib = name
    let depth = u_int(name.count)
    var size = 0
    guard sysctl(&mib, depth, nil, &size, nil, 0) == 0, size > 0 else {
        return nil
    }
    size += size / 4 + 4096
    var buffer = [UInt8](repeating: 0, count: size)
    guard sysctl(&mib, depth, &buffer, &size, nil, 0) == 0 else {
        return nil
    }
    return Array(buffer.prefix(size))
}

// Each service of an IOKit class. Returns the kernel's answer to the search.
@discardableResult
func services(_ className: String, _ body: (io_service_t) -> Void) -> kern_return_t {
    var iterator: io_iterator_t = 0
    let result = IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching(className), &iterator)
    guard result == KERN_SUCCESS else {
        return result
    }
    var service = IOIteratorNext(iterator)
    while service != 0 {
        body(service)
        IOObjectRelease(service)
        service = IOIteratorNext(iterator)
    }
    IOObjectRelease(iterator)
    return result
}

func entryID(_ entry: io_registry_entry_t) -> UInt64 {
    var id: UInt64 = 0
    IORegistryEntryGetRegistryEntryID(entry, &id)
    return id
}

func className(_ entry: io_object_t) -> String {
    (IOObjectCopyClass(entry)?.takeRetainedValue() as String?) ?? "unknown"
}

func property(_ entry: io_registry_entry_t, _ key: String) -> Any? {
    IORegistryEntryCreateCFProperty(entry, key as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue()
}

// MARK: - zone

func checkZone(_ report: Report, seconds: Int) {
    report.set("tz_variable_set", ProcessInfo.processInfo.environment["TZ"] != nil)
    var rows: [JSON] = []
    var offsets: [Int] = []
    for _ in 0..<seconds {
        var now = time_t()
        time(&now)
        var parts = tm()
        localtime_r(&now, &parts)
        var zone = "none"
        if let pointer = parts.tm_zone {
            zone = String(cString: pointer)
        }
        let offset = Int(parts.tm_gmtoff)
        offsets.append(offset)
        let row: JSON = [
            "epoch": Int(now), "hour": Int(parts.tm_hour), "minute": Int(parts.tm_min), "second": Int(parts.tm_sec),
            "zone": zone, "gmtoff": offset,
        ]
        rows.append(row)
        report.set("rows", rows)
        Thread.sleep(forTimeInterval: 1)
    }
    // True when one running process saw another offset after the job's change.
    report.set("offset_changed", Set(offsets).count > 1)
}

// MARK: - memory

func checkMemory(_ report: Report) {
    #if arch(arm64)
        report.set("arch", "arm64")
    #else
        report.set("arch", "x86_64")
    #endif
    report.set("translated", sysctlNumber("sysctl.proc_translated") ?? 0)
    let total = sysctlNumber("hw.memsize") ?? 0
    report.set("memsize", total)
    var page: vm_size_t = 0
    let pageResult = host_page_size(mach_host_self(), &page)
    report.set("host_page_size", Int(page))
    report.set("host_page_size_result", Int(pageResult))
    // The page size of the process, which is not the kernel's under Rosetta.
    report.set("process_page_size", Int(sysconf(_SC_PAGESIZE)))

    var statistics = vm_statistics64_data_t()
    var count = mach_msg_type_number_t(
        MemoryLayout<vm_statistics64_data_t>.stride / MemoryLayout<integer_t>.stride)
    let result = withUnsafeMutablePointer(to: &statistics) { pointer in
        pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { words in
            host_statistics64(mach_host_self(), HOST_VM_INFO64, words, &count)
        }
    }
    report.set("statistics_result", Int(result))
    let internalPages = Int(statistics.internal_page_count)
    let purgeable = Int(statistics.purgeable_count)
    let wired = Int(statistics.wire_count)
    let compressed = Int(statistics.compressor_page_count)
    let counters: JSON = [
        "free": Int(statistics.free_count), "active": Int(statistics.active_count),
        "inactive": Int(statistics.inactive_count), "speculative": Int(statistics.speculative_count),
        "external": Int(statistics.external_page_count), "internal": internalPages, "purgeable": purgeable,
        "wired": wired, "compressor": compressed,
    ]
    report.set("pages", counters)
    // The figure of the facts file: what the app would call used.
    let usedPages = internalPages - purgeable + wired + compressed
    let used = usedPages * Int(page)
    report.set("used", used)
    if total > 0 {
        report.set("used_percent", (Double(used) / Double(total) * 1000).rounded() / 10)
    }

    var swap = xsw_usage()
    var size = MemoryLayout<xsw_usage>.size
    if sysctlbyname("vm.swapusage", &swap, &size, nil, 0) == 0 {
        let usage: JSON = ["total": swap.xsu_total, "available": swap.xsu_avail, "used": swap.xsu_used]
        report.set("swap", usage)
    } else {
        report.set("swap", "not readable")
    }
}

// MARK: - processor

// The four tick counters of every logical processor.
func ticks() -> [[UInt32]]? {
    var processors: natural_t = 0
    var info: processor_info_array_t?
    var infoCount: mach_msg_type_number_t = 0
    let result = host_processor_info(
        mach_host_self(), PROCESSOR_CPU_LOAD_INFO, &processors, &info, &infoCount)
    guard result == KERN_SUCCESS, let words = info else {
        return nil
    }
    let states = Int(CPU_STATE_MAX)
    var cores: [[UInt32]] = []
    for core in 0..<Int(processors) {
        var values: [UInt32] = []
        for state in 0..<states {
            values.append(UInt32(bitPattern: words[core * states + state]))
        }
        cores.append(values)
    }
    vm_deallocate(
        mach_task_self_, vm_address_t(bitPattern: words),
        vm_size_t(Int(infoCount) * MemoryLayout<integer_t>.stride))
    return cores
}

func checkProcessor(_ report: Report) {
    report.set("brand", sysctlText("machdep.cpu.brand_string") ?? "not readable")
    report.set("physicalcpu", sysctlNumber("hw.physicalcpu") ?? -1)
    report.set("logicalcpu", sysctlNumber("hw.logicalcpu") ?? -1)
    report.set("nperflevels", sysctlNumber("hw.nperflevels") ?? -1)
    guard let first = ticks() else {
        report.set("ticks", "not readable")
        return
    }
    Thread.sleep(forTimeInterval: 0.5)
    guard let second = ticks(), second.count == first.count else {
        report.set("ticks", "not readable the second time")
        return
    }
    var loads: [Double] = []
    for (before, after) in zip(first, second) {
        var deltas: [UInt64] = []
        for state in 0..<before.count {
            deltas.append(UInt64(after[state] &- before[state]))
        }
        let all = deltas.reduce(0, +)
        let idle = deltas[Int(CPU_STATE_IDLE)]
        loads.append(all == 0 ? 0 : (Double(all - idle) / Double(all) * 1000).rounded() / 10)
    }
    report.set("cores", first.count)
    report.set("load_percent", loads)
    report.set("first_ticks", first.map { $0.map { Int($0) } })
}

// MARK: - gpu

func checkGpu(_ report: Report) {
    var accelerators: [JSON] = []
    var ids: Set<UInt64> = []
    let search = services("IOAccelerator") { service in
        let id = entryID(service)
        ids.insert(id)
        var numbers: JSON = [:]
        var others: [String] = []
        let statistics = property(service, "PerformanceStatistics") as? [String: Any]
        for (name, value) in statistics ?? [:] {
            if let figure = value as? NSNumber {
                numbers[name] = figure
            } else {
                others.append(name)
            }
        }
        let accelerator: JSON = [
            "entry_id": id, "class": className(service), "has_statistics": statistics != nil,
            "statistics": numbers, "other_names": others.sorted(),
        ]
        accelerators.append(accelerator)
    }
    report.set("search_result", Int(search))
    report.set("accelerators", accelerators)

    let devices = MTLCopyAllDevices().map { device -> JSON in
        let id = device.registryID
        // What the registry holds under the Metal identifier, when it is not an accelerator itself.
        var found = "nothing"
        let entry = IOServiceGetMatchingService(kIOMainPortDefault, IORegistryEntryIDMatching(id))
        if entry != 0 {
            found = className(entry)
            IOObjectRelease(entry)
        }
        return [
            "name": device.name, "registry_id": id, "entry_class": found, "is_accelerator_id": ids.contains(id),
        ]
    }
    report.set("devices", devices)
}

// MARK: - network

// The interface counters of net.link.generic.ifdata (struct ifmibdata, 180 bytes, its struct if_data64 at 52) and of
// the NET_RT_IFLIST2 list (struct if_msghdr2, its struct if_data64 at 32). ifi_ibytes is at 64 and ifi_obytes at 72
// of struct if_data64. bsd/net/if_mib.h, if_var.h and if.h of apple-oss-distributions/xnu, tags xnu-11417.140.69
// (macOS 15) and xnu-12377.121.6 (macOS 26); the offsets were computed with a C compiler from those definitions.
let ifmibData = 52
let listData = 32
let inBytes = 64
let outBytes = 72

func mibCounters(_ index: Int32) -> (UInt64, UInt64)? {
    // CTL_NET, PF_LINK, NETLINK_GENERIC, IFMIB_IFDATA, index, IFDATA_GENERAL
    guard let bytes = sysctlBytes([4, 18, 0, 2, index, 1]), bytes.count >= ifmibData + outBytes + 8 else {
        return nil
    }
    return (number(bytes, ifmibData + inBytes, 8), number(bytes, ifmibData + outBytes, 8))
}

func listCounters() -> [Int: (UInt64, UInt64)] {
    var counters: [Int: (UInt64, UInt64)] = [:]
    // CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, 0
    guard let bytes = sysctlBytes([4, 17, 0, 0, 6, 0]) else {
        return counters
    }
    var offset = 0
    while offset + 4 <= bytes.count {
        let length = Int(number(bytes, offset, 2))
        if length == 0 || offset + length > bytes.count {
            break
        }
        // RTM_IFINFO2; the address messages between them are skipped, and no address is read.
        if bytes[offset + 3] == 0x12 && length >= listData + outBytes + 8 {
            let index = Int(number(bytes, offset + 12, 2))
            counters[index] = (
                number(bytes, offset + listData + inBytes, 8), number(bytes, offset + listData + outBytes, 8))
        }
        offset += length
    }
    return counters
}

func checkNetwork(_ report: Report) {
    let listed = listCounters()
    var interfaces: [JSON] = []
    for index in 1...128 {
        var buffer = [CChar](repeating: 0, count: 32)
        guard if_indextoname(UInt32(index), &buffer) != nil else {
            continue
        }
        let name = text(buffer.map { UInt8(bitPattern: $0) })
        var row: JSON = ["index": index, "name": name]
        if let mib = mibCounters(Int32(index)) {
            row["mib_in"] = mib.0
            row["mib_out"] = mib.1
        }
        if let list = listed[index] {
            row["list_in"] = list.0
            row["list_out"] = list.1
            // The kernel rounds this route down to 1024 where it also cuts it to 32 bits.
            row["list_rounded"] = list.0 % 1024 == 0 && list.1 % 1024 == 0
        }
        interfaces.append(row)
    }
    report.set("interfaces", interfaces)

    // The names a user knows. The hardware address of an interface is never asked for.
    var configured: [JSON] = []
    for item in SCNetworkInterfaceCopyAll() as NSArray {
        let interface = item as! SCNetworkInterface
        let row: JSON = [
            "bsd_name": (SCNetworkInterfaceGetBSDName(interface) as String?) ?? "none",
            "display_name": (SCNetworkInterfaceGetLocalizedDisplayName(interface) as String?) ?? "none",
            "type": (SCNetworkInterfaceGetInterfaceType(interface) as String?) ?? "none",
        ]
        configured.append(row)
    }
    report.set("configured", configured)

    let global = SCDynamicStoreCopyValue(nil, "State:/Network/Global/IPv4" as CFString) as? [String: Any]
    report.set("primary", (global?["PrimaryInterface"] as? String) ?? "none")
}

// MARK: - ping

func checksum(_ bytes: [UInt8]) -> UInt16 {
    var sum: UInt32 = 0
    for index in stride(from: 0, to: bytes.count, by: 2) {
        let high = UInt32(bytes[index]) << 8
        let low = index + 1 < bytes.count ? UInt32(bytes[index + 1]) : 0
        sum += high | low
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16)
    }
    return ~UInt16(truncatingIfNeeded: sum)
}

func checkPing(_ report: Report, address: String) {
    report.set("address", address)
    let socketDescriptor = socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP)
    report.set("socket", socketDescriptor >= 0 ? "open" : "errno \(errno)")
    guard socketDescriptor >= 0 else {
        return
    }
    defer { close(socketDescriptor) }
    var target = sockaddr_in()
    target.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    target.sin_family = sa_family_t(AF_INET)
    guard inet_pton(AF_INET, address, &target.sin_addr) == 1 else {
        report.set("error", "not an IPv4 address")
        return
    }
    let connected = withUnsafePointer(to: &target) { pointer in
        pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { generic in
            connect(socketDescriptor, generic, socklen_t(MemoryLayout<sockaddr_in>.size))
        }
    }
    report.set("connected", connected == 0 ? "yes" : "errno \(errno)")
    guard connected == 0 else {
        return
    }
    var limit = timeval(tv_sec: 1, tv_usec: 0)
    setsockopt(socketDescriptor, SOL_SOCKET, SO_RCVTIMEO, &limit, socklen_t(MemoryLayout<timeval>.size))

    // Echo request: type 8, code 0, checksum, identifier, sequence 1, 32 bytes of data.
    let identifier = UInt16(truncatingIfNeeded: getpid())
    var request: [UInt8] = [8, 0, 0, 0, UInt8(identifier >> 8), UInt8(identifier & 0xff), 0, 1]
    request.append(contentsOf: [UInt8](repeating: 0x61, count: 32))
    let sum = checksum(request)
    request[2] = UInt8(sum >> 8)
    request[3] = UInt8(sum & 0xff)

    let start = DispatchTime.now().uptimeNanoseconds
    let sent = send(socketDescriptor, request, request.count, 0)
    let sentText = sent == request.count ? "yes" : "errno \(errno)"
    // Written last: every fact is written to a file, and that would count as time of the reply.
    defer { report.set("sent", sentText) }
    var others = 0
    while DispatchTime.now().uptimeNanoseconds - start < 1_000_000_000 {
        var reply = [UInt8](repeating: 0, count: 1500)
        let room = reply.count
        let length = recv(socketDescriptor, &reply, room, 0)
        let receiveError = errno
        let arrived = milliseconds(since: start)
        if length < 8 {
            report.set("receive_errno", Int(receiveError))
            break
        }
        // A reply arrives with its IPv4 header in front of the ICMP message.
        let hasHeader = reply[0] >> 4 == 4
        let header = hasHeader ? Int(reply[0] & 0x0f) * 4 : 0
        // An echo reply (type 0) with the request's identifier and sequence.
        guard length >= header + 8, reply[header] == 0, reply[(header + 4)..<(header + 8)].elementsEqual(request[4..<8])
        else {
            others += 1
            continue
        }
        report.set("reply", true)
        report.set("milliseconds", arrived)
        report.set("length", length)
        report.set("ip_header", hasHeader)
        if hasHeader {
            report.set("ttl", Int(reply[8]))
            // XNU hands over ip_len and ip_off in the byte order of the machine: the flags are in the second byte.
            report.set("dont_fragment", reply[7] & 0x40 != 0)
        }
        report.set("other_messages", others)
        return
    }
    report.set("reply", false)
    report.set("other_messages", others)
}

// MARK: - storage

// bsd/sys/mount.h of xnu-11417.140.69 and xnu-12377.121.6.
let mountFlagNames: [(UInt32, String)] = [
    (0x0000_0001, "rdonly"), (0x0000_0200, "removable"), (0x0000_0400, "quarantine"), (0x0000_1000, "local"),
    (0x0000_4000, "rootfs"), (0x0010_0000, "dontbrowse"), (0x0020_0000, "ignore_ownership"),
    (0x0040_0000, "automounted"), (0x0080_0000, "journaled"), (0x4000_0000, "snapshot"),
]

// The disk image the job attaches: the one volume under /Volumes whose name may be printed.
let ownVolume = "/Volumes/SucroseProbe"

func checkStorage(_ report: Report) {
    let expected = getfsstat(nil, 0, MNT_NOWAIT)
    // Not [statfs](...): there the name is the function's and not the structure's.
    var entries: [statfs] = Array(repeating: statfs(), count: max(Int(expected), 0) + 8)
    let got = entries.withUnsafeMutableBufferPointer { buffer in
        getfsstat(buffer.baseAddress, Int32(buffer.count * MemoryLayout<statfs>.stride), MNT_NOWAIT)
    }
    report.set("mounted", Int(got))
    var volumes: [JSON] = []
    var kept: [String] = []
    // Volumes under /Volumes that are not the job's own image: their names are not printed.
    var others = 0
    for entry in entries.prefix(max(Int(got), 0)) {
        let mount = fixedText(entry.f_mntonname)
        let flags = entry.f_flags
        // The mount point of a simulator runtime holds a UUID.
        var shown = mount.replacingOccurrences(
            of: "[0-9A-Fa-f]{8}(-[0-9A-Fa-f]{4}){3}-[0-9A-Fa-f]{12}", with: "(uuid)", options: .regularExpression)
        if mount.hasPrefix("/Volumes/") && mount != ownVolume {
            others += 1
            shown = "/Volumes/(other-\(others))"
        }
        let names = mountFlagNames.filter { flags & $0.0 != 0 }.map { $0.1 }
        let browsable = !names.contains("dontbrowse")
        let local = names.contains("local")
        var volume: JSON = [
            "mount": shown, "type": fixedText(entry.f_fstypename), "flags": names, "flag_bits": Int(flags),
            "block_size": Int(entry.f_bsize), "blocks": entry.f_blocks, "blocks_free": entry.f_bfree,
            "blocks_available": entry.f_bavail, "kept": browsable,
        ]
        if browsable {
            kept.append(shown)
        }
        // Capacity keys only for local volumes a user sees: they can block on a share that does not answer. Nothing
        // on a volume is opened or listed.
        if browsable && local {
            let keys: Set<URLResourceKey> = [
                .volumeAvailableCapacityForImportantUsageKey, .volumeAvailableCapacityKey, .volumeTotalCapacityKey,
                .volumeNameKey, .volumeUUIDStringKey, .volumeIsRemovableKey, .volumeIsEjectableKey,
                .volumeIsInternalKey,
            ]
            do {
                let values = try URL(fileURLWithPath: mount).resourceValues(forKeys: keys)
                volume["important"] = values.volumeAvailableCapacityForImportantUsage ?? -1
                volume["available"] = values.volumeAvailableCapacity ?? -1
                volume["total"] = values.volumeTotalCapacity ?? -1
                volume["removable"] = values.volumeIsRemovable ?? false
                volume["ejectable"] = values.volumeIsEjectable ?? false
                volume["internal"] = values.volumeIsInternal ?? false
                // The identifier itself is never printed.
                volume["uuid_length"] = values.volumeUUIDString?.count ?? 0
                if mount == "/" || mount == ownVolume {
                    volume["name"] = values.volumeName ?? "none"
                } else {
                    volume["name_length"] = values.volumeName?.count ?? 0
                }
            } catch {
                volume["keys_error"] = (error as NSError).code
            }
        }
        volumes.append(volume)
        report.set("volumes", volumes)
    }
    report.set("kept", kept)

    var drivers: [JSON] = []
    let search = services("IOBlockStorageDriver") { driver in
        let statistics = property(driver, "Statistics") as? [String: Any]
        var names: [String] = []
        var iterator: io_iterator_t = 0
        if IORegistryEntryCreateIterator(
            driver, "IOService", IOOptionBits(kIORegistryIterateRecursively), &iterator) == KERN_SUCCESS
        {
            var child = IOIteratorNext(iterator)
            while child != 0 {
                if let name = property(child, "BSD Name") as? String {
                    names.append(name)
                }
                IOObjectRelease(child)
                child = IOIteratorNext(iterator)
            }
            IOObjectRelease(iterator)
        }
        var row: JSON = ["bsd_names": names.sorted(), "has_statistics": statistics != nil]
        if let read = statistics?["Bytes (Read)"] as? NSNumber {
            row["bytes_read"] = read
        }
        if let written = statistics?["Bytes (Write)"] as? NSNumber {
            row["bytes_written"] = written
        }
        drivers.append(row)
    }
    report.set("search_result", Int(search))
    report.set("drivers", drivers)
}

// MARK: - power

// The values of a power source that say nothing about the single battery; of every other key only the name.
let shownPowerValues: Set<String> = [
    "Type", "Power Source State", "Is Present", "Is Charging", "Current Capacity", "Max Capacity", "Time to Empty",
    "BatteryHealth",
]

func checkPower(_ report: Report) {
    guard let blob = IOPSCopyPowerSourcesInfo()?.takeRetainedValue() else {
        report.set("sources", "not readable")
        return
    }
    let list = IOPSCopyPowerSourcesList(blob).takeRetainedValue() as [CFTypeRef]
    report.set("count", list.count)
    var sources: [JSON] = []
    for source in list {
        let description = IOPSGetPowerSourceDescription(blob, source)?.takeUnretainedValue() as? [String: Any]
        var shown: JSON = [:]
        for (key, value) in description ?? [:] where shownPowerValues.contains(key) {
            shown[key] = "\(value)"
        }
        let row: JSON = ["keys": (description ?? [:]).keys.sorted(), "values": shown]
        sources.append(row)
    }
    report.set("sources", sources)
}

// MARK: - firmware

// The keys whose values name a model, a maker, a version or a date. Nothing else is printed as text: a serial number,
// a UUID, a chip identifier or a hardware address stays a length, and so does every key that is not on this list.
let shownValues: Set<String> = [
    "hw.model", "model", "product-name", "manufacturer", "board-id", "version", "vendor", "release-date",
    "system-firmware-version", "firmware-version", "iboot-stage-one-tag", "time-stamp",
]

// One value as its type and length, and as text only for a key of shownValues.
func describe(_ key: String, _ value: Any) -> JSON {
    var row: JSON = [:]
    var shown: String?
    if let string = value as? String {
        row["type"] = "string"
        row["length"] = string.utf8.count
        shown = string
    } else if let data = value as? Data {
        row["type"] = "data"
        row["length"] = data.count
        // Device tree text ends with a NUL; anything that is not plain text stays a length.
        let bytes = Array(Array(data).prefix { $0 != 0 })
        if !bytes.isEmpty && bytes.allSatisfy({ $0 >= 32 && $0 < 127 }) {
            shown = String(decoding: bytes, as: UTF8.self)
        }
    } else if let figure = value as? NSNumber {
        row["type"] = "number"
        shown = "\(figure)"
    } else if let list = value as? [Any] {
        row["type"] = "array"
        row["length"] = list.count
    } else if let map = value as? [String: Any] {
        row["type"] = "dictionary"
        row["length"] = map.count
    } else {
        row["type"] = "other"
    }
    if shownValues.contains(key), let string = shown {
        row["text"] = string
    }
    return row
}

func nodeFacts(_ name: String, _ entry: io_registry_entry_t) -> JSON {
    if entry == 0 {
        return ["node": name, "present": false]
    }
    var reference: Unmanaged<CFMutableDictionary>?
    let result = IORegistryEntryCreateCFProperties(entry, &reference, kCFAllocatorDefault, 0)
    let properties = reference?.takeRetainedValue() as? [String: Any]
    var keys: JSON = [:]
    for (key, value) in properties ?? [:] {
        keys[key] = describe(key, value)
    }
    return ["node": name, "present": true, "result": Int(result), "keys": keys]
}

func checkFirmware(_ report: Report) {
    let model = sysctlText("hw.model") ?? "not readable"
    report.set("hw.model", model)
    var nodes: [JSON] = []
    let expert = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOPlatformExpertDevice"))
    nodes.append(nodeFacts("IOPlatformExpertDevice", expert))
    if expert != 0 {
        IOObjectRelease(expert)
    }
    for path in ["IODeviceTree:/", "IODeviceTree:/chosen", "IODeviceTree:/rom", "IODeviceTree:/product"] {
        let entry = IORegistryEntryFromPath(kIOMainPortDefault, path)
        nodes.append(nodeFacts(path, entry))
        if entry != 0 {
            IOObjectRelease(entry)
        }
    }
    report.set("nodes", nodes)
}

// MARK: - processes

// Apple's own tools for another computer's access, and the names of the virtual machines the job asks about. Of every
// other process only the count is printed.
let appleNames: Set<String> = [
    "screensharingd", "ScreensharingAgent", "ARDAgent", "Screen Sharing", "SSMenuAgent", "remotemanagementd",
]
let machineNames = ["vmware-vmx", "prl_client_app", "com.apple.Virtualization.VirtualMachine"]

func checkProcesses(_ report: Report) {
    let start = DispatchTime.now().uptimeNanoseconds
    let expected = proc_listallpids(nil, 0)
    let capacity = max(Int(expected), 0) + 256
    let pidBytes = Int32(capacity * MemoryLayout<pid_t>.stride)
    var pids = [pid_t](repeating: 0, count: capacity)
    let listed = proc_listallpids(&pids, pidBytes)
    var names: [String] = []
    var buffer = [UInt8](repeating: 0, count: 4096)
    for pid in pids.prefix(max(Int(listed), 0)) where pid > 0 {
        let length = buffer.withUnsafeMutableBytes { raw in
            proc_pidpath(pid, raw.baseAddress, UInt32(raw.count))
        }
        if length > 0 {
            let path = String(decoding: buffer.prefix(Int(length)), as: UTF8.self)
            names.append((path as NSString).lastPathComponent)
        }
    }
    let elapsed = milliseconds(since: start)

    // PROC_UID_ONLY is 4 (bsd/sys/proc_info.h); this call answers in bytes, not in processes.
    var own = [pid_t](repeating: 0, count: capacity)
    let ownBytes = proc_listpids(4, getuid(), &own, pidBytes)
    let ownCount = own.prefix(max(Int(ownBytes), 0) / MemoryLayout<pid_t>.stride).filter { $0 > 0 }.count

    report.set("all", Int(listed))
    report.set("own_user", ownCount)
    report.set("paths", names.count)
    report.set("list_and_path_milliseconds", elapsed)
    report.set("apple_names", Array(appleNames.intersection(names)).sorted())
    var machines: JSON = [:]
    for name in machineNames {
        machines[name] = names.contains(name)
    }
    report.set("machines", machines)
}

// MARK: - tcp

// The layout of net.inet.tcp.pcblist_n. The structures are private: bsd/netinet/in_pcb.h (xinpgen, xinpcb_n),
// tcp_var.h (xtcpcb_n), bsd/sys/socketvar.h (xsocket_n and the XSO_ kinds), all under "#pragma pack(4)", and
// get_pcblist_n of bsd/netinet/in_pcblist.c of apple-oss-distributions/xnu, tags xnu-11417.140.69 (macOS 15) and
// xnu-12377.121.6 (macOS 26), the same in both; the offsets were computed with a C compiler from those definitions.
// The buffer is a struct xinpgen (24 bytes, its first word its length), then items that each start with their length
// and kind and are followed at the next multiple of 8, then a closing xinpgen. A connection is one item of each of the
// six kinds. xsocket_n (104 bytes) is only counted and measured here.
let kindSocket: UInt32 = 0x001
let kindInpcb: UInt32 = 0x010
let kindTcpcb: UInt32 = 0x020
let allKinds: UInt32 = 0x03f
let xinpgenSize = 24
let inpForeignPort = 16
let inpLocalPort = 18
let inpVersionFlags = 44
let tcpState = 36
let established = 4

func round8(_ value: Int) -> Int {
    (value + 7) & ~7
}

// A port is stored in network byte order.
func port(_ bytes: [UInt8], _ offset: Int) -> Int {
    Int(bytes[offset]) << 8 | Int(bytes[offset + 1])
}

func checkTcp(_ report: Report, wanted: Int) {
    report.set("port", wanted)
    var size = 0
    let name = "net.inet.tcp.pcblist_n"
    guard sysctlbyname(name, nil, &size, nil, 0) == 0, size > 0 else {
        report.set("error", "size errno \(errno)")
        return
    }
    size += size / 4 + 4096
    var buffer = [UInt8](repeating: 0, count: size)
    guard sysctlbyname(name, &buffer, &size, nil, 0) == 0, size >= xinpgenSize else {
        report.set("error", "read errno \(errno)")
        return
    }
    report.set("bytes", size)
    let headerLength = Int(number(buffer, 0, 4))
    report.set("header_length", headerLength)
    report.set("header_count", Int(number(buffer, 4, 4)))

    var offset = round8(headerLength)
    var mask: UInt32 = 0
    var inpcb: (Int, Int)?
    var tcpcb: (Int, Int)?
    var lengths: [UInt32: Set<Int>] = [:]
    var connections = 0
    var short = 0
    var states: [Int: Int] = [:]
    var local: [JSON] = []
    var foreign: [JSON] = []
    var establishedLocal = 0
    while offset + 8 <= size {
        let length = Int(number(buffer, offset, 4))
        let kind = UInt32(truncatingIfNeeded: number(buffer, offset + 4, 4))
        if length <= xinpgenSize {
            break
        }
        if offset + length > size {
            report.set("error", "an item runs past the buffer at \(offset)")
            break
        }
        lengths[kind, default: []].insert(length)
        // A kind that comes a second time starts the next connection.
        if mask & kind != 0 {
            mask = 0
            inpcb = nil
            tcpcb = nil
        }
        mask |= kind
        if kind == kindInpcb {
            inpcb = (offset, length)
        }
        if kind == kindTcpcb {
            tcpcb = (offset, length)
        }
        offset += round8(length)
        if mask != allKinds {
            continue
        }
        if let inp = inpcb, let tcp = tcpcb, inp.1 > inpVersionFlags, tcp.1 >= tcpState + 4 {
            connections += 1
            let localPort = port(buffer, inp.0 + inpLocalPort)
            let foreignPort = port(buffer, inp.0 + inpForeignPort)
            let state = Int(number(buffer, tcp.0 + tcpState, 4))
            states[state, default: 0] += 1
            let row: JSON = [
                "local_port": localPort, "foreign_port": foreignPort, "state": state,
                "version_flags": Int(buffer[inp.0 + inpVersionFlags]),
            ]
            if localPort == wanted {
                local.append(row)
                if state == established {
                    establishedLocal += 1
                }
            }
            if foreignPort == wanted {
                foreign.append(row)
            }
        } else {
            short += 1
        }
        mask = 0
        inpcb = nil
        tcpcb = nil
    }
    var sizes: JSON = [:]
    for (kind, seen) in lengths {
        sizes["\(kind)"] = seen.sorted()
    }
    report.set("item_lengths", sizes)
    report.set("socket_items_seen", lengths[kindSocket] != nil)
    report.set("connections", connections)
    report.set("too_short", short)
    var counted: JSON = [:]
    for (state, count) in states {
        counted["\(state)"] = count
    }
    report.set("states", counted)
    report.set("local_rows", local)
    report.set("foreign_rows", foreign)
    report.set("established_on_local_port", establishedLocal)
}

// MARK: - Main

func usage() -> Int32 {
    note("usage: round-d-system zone <s>|memory|processor|gpu|network|ping <address>|storage|power|firmware")
    note("       |processes|tcp <port>")
    return 2
}

func run(_ raw: [String]) -> Int32 {
    guard raw.count > 1 else {
        return usage()
    }
    let check = raw[1]
    let rest = Array(raw.dropFirst(2))
    let report = Report(check: check, arguments: rest)
    let seconds = check == "zone" ? rest.first.flatMap({ Int($0) }) ?? 0 : 0
    startWatchdog(report, seconds: Double(seconds) + 20)
    switch check {
    case "zone":
        guard seconds > 0 else {
            return usage()
        }
        checkZone(report, seconds: seconds)
    case "memory":
        checkMemory(report)
    case "processor":
        checkProcessor(report)
    case "gpu":
        checkGpu(report)
    case "network":
        checkNetwork(report)
    case "ping":
        guard let address = rest.first else {
            return usage()
        }
        checkPing(report, address: address)
    case "storage":
        checkStorage(report)
    case "power":
        checkPower(report)
    case "firmware":
        checkFirmware(report)
    case "processes":
        checkProcesses(report)
    case "tcp":
        guard let wanted = rest.first.flatMap({ Int($0) }) else {
            return usage()
        }
        checkTcp(report, wanted: wanted)
    default:
        return usage()
    }
    report.emit(ok: true)
    return 0
}

exit(run(CommandLine.arguments))
