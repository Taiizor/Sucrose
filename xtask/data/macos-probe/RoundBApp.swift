// RoundBApp.swift: the throwaway login item and reopen bundle of Round B (plan 06-09, 06-CONTEXT D-33 and D-50).
//
// It answers, on the GitHub-hosted macOS images, whether macOS accepts the login item of an app signed ad hoc or with a
// self-signed certificate, whether the arguments of the bundled agent reach the program, whether a child in a session
// of its own survives "unregister", and which process of one bundle gets the reopen event. It is not product code and
// it is not built by Cargo. .github/workflows/macos-probe.yml compiles it (swiftc), puts it into Probe.app and runs it;
// rust.yml registers it once more beside Sucrose.app, to compare the two login items on one runner.
//
//     probe                  logs itself, starts itself once as --child and runs until it is ended
//     probe --child          a second process of the same bundle with an NSApplication, as a renderer is
//     probe --login          what the agent runs: logs, starts "sleep 60" in a session of its own and ends
//     probe --register|--unregister|--status     the SMAppService calls; one JSON object on stdout
//
// The log is $HOME/round-b/app.log.

import AppKit
import Foundation
import ServiceManagement

let agentPlistName = "dev.sucrose.probe.plist"

// Appends one line to the log. One write in append mode, so two processes do not mix their lines.
func record(_ line: String) {
    let folder = NSHomeDirectory() + "/round-b"
    try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
    if let file = fopen(folder + "/app.log", "a") {
        fputs(line + "\n", file)
        fclose(file)
    }
}

final class ProbeDelegate: NSObject, NSApplicationDelegate {
    let role: String

    init(role: String) {
        self.role = role
        super.init()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        record("running pid=\(getpid()) role=\(role)")
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        record("reopen pid=\(getpid()) role=\(role) visible_windows=\(flag)")
        return false
    }
}

@MainActor
func runApplication(role: String) {
    let app = NSApplication.shared
    let delegate = ProbeDelegate(role: role)
    app.delegate = delegate
    app.setActivationPolicy(.accessory)
    // No process of the probe stays behind, whatever happens to the job.
    DispatchQueue.main.asyncAfter(deadline: .now() + 180) { exit(0) }
    // NSApplication keeps its delegate weakly.
    withExtendedLifetime(delegate) {
        app.run()
    }
}

// "sleep 60" as the leader of a session of its own, as a renderer of Sucrose would be started.
func startSleepInOwnSession() {
    var attributes: posix_spawnattr_t?
    posix_spawnattr_init(&attributes)
    // POSIX_SPAWN_SETSID of <spawn.h>.
    posix_spawnattr_setflags(&attributes, Int16(0x0400))
    var argv: [UnsafeMutablePointer<CChar>?] = [strdup("/bin/sleep"), strdup("60"), nil]
    var pid: pid_t = 0
    let status = posix_spawn(&pid, "/bin/sleep", nil, &attributes, &argv, nil)
    record("spawned sleep pid=\(pid) status=\(status) session=\(getsid(pid))")
    posix_spawnattr_destroy(&attributes)
}

// Registers, unregisters or reads the bundled LaunchAgent and prints the status number before and after.
func service(_ verb: String) {
    let item = SMAppService.agent(plistName: agentPlistName)
    var facts: [String: Any] = ["verb": verb, "status_before": item.status.rawValue]
    do {
        if verb == "--register" {
            try item.register()
        } else if verb == "--unregister" {
            try item.unregister()
        }
    } catch {
        let failure = error as NSError
        facts["error"] = [
            "domain": failure.domain, "code": failure.code, "text": failure.localizedDescription,
        ] as [String: Any]
    }
    facts["status"] = item.status.rawValue
    if let data = try? JSONSerialization.data(withJSONObject: facts, options: [.sortedKeys]) {
        print(String(decoding: data, as: UTF8.self))
    }
}

let arguments = Array(CommandLine.arguments.dropFirst())
switch arguments.first ?? "" {
case "--register", "--unregister", "--status":
    service(arguments[0])
    exit(0)
case "--login":
    record("login pid=\(getpid()) ppid=\(getppid()) args=\(CommandLine.arguments)")
    startSleepInOwnSession()
    exit(0)
case "--child":
    record("start pid=\(getpid()) ppid=\(getppid()) args=\(CommandLine.arguments)")
    MainActor.assumeIsolated { runApplication(role: "child") }
default:
    record("start pid=\(getpid()) ppid=\(getppid()) args=\(CommandLine.arguments)")
    let child = Process()
    child.executableURL = Bundle.main.executableURL
    child.arguments = ["--child"]
    do {
        try child.run()
    } catch {
        record("the child did not start: \(error)")
    }
    MainActor.assumeIsolated { runApplication(role: "main") }
}
exit(0)
