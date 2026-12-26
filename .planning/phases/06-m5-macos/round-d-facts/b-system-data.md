# Phase 6 Round D facts, topic B: system data, processes, rules (researched 2026-12-26)

Tags: [V] = VERIFIED (source opened this run), [C] = CITED (secondary), [A] = ASSUMED.
Short names: XNU = github.com/apple-oss-distributions/xnu, tag xnu-12377.121.6 (macOS 26); xnu-10002.1.13 = macOS 14.
sysinfo = crate 0.40.4 source (static.crates.io). Stats = github.com/exelban/stats (master). fastfetch = github.com/fastfetch-cli/fastfetch (dev).
Nothing here ran on a Mac.

## 0. Common to all groups
- Every macOS reader is missing today: date, memory, processor, graphic, ping, adapters, throughput, storage, battery payload, bios, motherboard, device_lists, ProcessWatch return Unsupported off Windows [V: crates/sucrose-sysinfo/src/*.rs, cfg(not(windows)) arms]. Only power_status has a mac arm (power/mac.rs).
- `device_lists()` (graphics, network, processor names, core count for the Analytic post) is Windows-only too [V: wmi_info.rs; apps/sucrose/src/telemetry.rs:553]. Include it in Round D (Metal names, SCNetworkInterface names, brand string, hw.physicalcpu).
- Recommend direct libc/mach/IOKit reads, not the `sysinfo` crate: one reason, its disk, network and process filters do not match the legacy payload (it drops network volumes, unix/apple/disk.rs `local_only`) [V].
- Crates: libc 0.2.191 has host_statistics64, host_processor_info, vm_deallocate, vm_statistics64, ifmibdata, if_data64, xsw_usage, proc_listallpids, proc_pidpath, getfsstat, localtime_r [V: libc src/unix/bsd/apple/mod.rs, unix/mod.rs]. libc's `mach_host_self` and `mach_task_self` are `#[deprecated(note = "Use the mach2 crate instead")]` (mod.rs 4759-4761, 5450-5452) [V], so `clippy -D warnings` fails on them. Add `mach2` as a direct dependency (0.6.0 already in Cargo.lock; BSD-2-Clause OR MIT OR Apache-2.0; 97.7 M downloads, latest 0.8.1) [V: Cargo.lock, crates.io API].
- One possibly new crate: `objc2-system-configuration` 0.3.2 (Zlib OR Apache-2.0 OR MIT, 43.1 M downloads, objc2 family; not in Cargo.lock) for SCNetworkInterface, features `SCNetworkConfiguration`, `SCDynamicStore` [V: crates.io API, crate source]. (`system-configuration` 0.6.1 is already in the lock; whether it wraps the display name was not checked, so objc2 is the recommendation [A].)
- IOKit registry calls are in objc2-io-kit 0.3.2 (already used with feature "ps"); confirm the feature set at build [V crate source / A features].

## 1. Memory
- Calls: `sysctlbyname("hw.memsize")` (u64 bytes), `host_statistics64(host, HOST_VM_INFO64)` (page counts), `host_page_size()`, `sysctl {CTL_VM, VM_SWAPUSAGE}` -> xsw_usage (bytes). No permission. Microseconds [A].
- Page size: use `host_page_size()` (or `vm_kernel_page_size`), NOT sysconf/hw.pagesize. libsyscall returns the kernel page size [V: XNU libsyscall/mach/mach_init.c ~89-93]; under Rosetta the process page size is 4 KiB while counts are 16 KiB pages, a 4x error [C: github.com/shadexternals/mesa/pull/2, github.com/SkidGod4444/sapient/pull/122]. arm64 16 KiB, x86_64 4 KiB.
- Used formula (recommended): `(internal_page_count - purgeable_count + wire_count + compressor_page_count) * page` [V: sysinfo unix/apple/system.rs refresh_memory_specifics]. Apple defines Memory Used, App Memory, Wired, Compressed but publishes no page-counter formula [V: support.apple.com/guide/activity-monitor/view-memory-usage-actmntr1004/mac]; that this equals Activity Monitor is [A]. Stats uses a variant: active+inactive+speculative+wired+compressed-purgeable-external [V: Stats Modules/RAM/readers.swift:48-58].
- XNU rate-limits host_statistics64 for non-platform binaries: a random number (max 10) of fresh reads per 1 s window, then cached values [V: XNU osfmk/kern/host.c 586-587, 769-815]. A 1 s poll is fine.
- Mapping into the existing `MemoryStatus` (memory.rs): total_physical = memsize; available_physical = memsize - used; so MemoryUsed/Load follow.
- No counterpart: Windows `ullTotalPageFile` is the commit limit (RAM + page files); macOS has none. Recommend total = memsize + xsu_total, available = (memsize - used) + xsu_avail: it keeps the Windows meaning and never divides by 0 when no swap exists [A]. Swap files are created on demand, so the total moves [A]. Record the difference in FEATURES.md. The Memory rule reads the same snapshot (service.rs:2035).
- VM/CI: values are those of the guest. CI print: hw.memsize, the four counters, page size, `vm_stat`, `sysctl vm.swapusage`, also from an x86_64 build under Rosetta.

## 2. Processor
- `host_processor_info(host, PROCESSOR_CPU_LOAD_INFO, &ncpu, &info, &count)`: per logical CPU, CPU_STATE_MAX (4) ticks: user, system, idle, nice. Free EVERY result with `vm_deallocate(mach_task_self(), info, count * 4)` [V: sysinfo unix/apple/cpu.rs CpuData::drop; Stats Modules/CPU/readers.swift:45,86]. Load = delta(user+system+nice) / delta(all); use wrapping subtraction (32-bit tick counters) [A]. Total = sum over cores. Needs two samples: keep the 250 ms minimum interval of the Windows sampler. No permission.
- Name: `machdep.cpu.brand_string` ("Apple M2" or the Intel string) [V: sysinfo cpu.rs get_vendor_id_and_brand]. Core = `hw.physicalcpu`, Thread and ProcessorCount = `hw.logicalcpu` [V: XNU bsd/kern/kern_mib.c:952-955].
- P/E cores: `hw.nperflevels`, `hw.perflevelN.physicalcpu` [V: kern_mib.c:1015-1024]; arm64 only in practice. The payload has no field for them: not needed.
- Keep the legacy constants "Timer100NsInverse" / 557909248 and names "Core #n" (processor.rs).
- VM: brand reads like "Apple M1 (Virtual)" [A]; perflevels may be 1 [A]. CI print: brand_string, hw.physicalcpu, logicalcpu, nperflevels, two tick samples.

## 3. Graphics
- Adapter list already exists on macOS: Metal; `name`, `luid` = MTLDevice.registryID in PDH form, vendor_id read from the name (Apple 0x106B) [V: crates/sucrose-platform/src/os_macos/gpu.rs, lib.rs:603-615; apps/sucrose/src/signals.rs:50].
- Gap: `vendor_name()` knows AMD/Intel/NVIDIA/Microsoft only, so Apple GPUs would report Manufacturer "Unknown" [V: graphic.rs]. Add Apple 0x106B -> "Apple" (new value; note in FEATURES.md).
- Load: IOKit services matching "IOAccelerator", property dictionary "PerformanceStatistics", key **"Device Utilization %"** (0-100, instantaneous, no priming) [V: sysinfo unix/apple/gpu.rs; Stats Modules/GPU/reader.swift; fastfetch gpu_apple.c]. Fallbacks: "Device Utilization" (sysinfo), "GPU Activity(%)" (Stats, older AMD/Intel drivers), "GPU Core Utilization" / 1e7 (fastfetch, NVIDIA). No permission, no private framework; the dictionary keys are undocumented.
- Matching an adapter to its service: MTLDevice.registryID is "the GPU device's registry identifier" [V: developer.apple.com/documentation/metal/mtldevice/registryid]; that it equals the IOAccelerator entry's IORegistryEntryID is [A]. Look up with IORegistryEntryIDMatching, fall back to the only accelerator.
- Payload is Max, Min, Now, Name, State, Manufacturer only; Luid and Instances are commented out in legacy [V: src/Project/Sucrose.Backgroundog/Extension/Data.cs:126-138]. So VRAM is NOT needed. (If ever: "In use system memory", "Alloc system memory" on unified memory; "vramUsedBytes"/"vramFreeBytes" on AMD [V: fastfetch].)
- Windows sums 3D engines only; macOS is whole-device utilization: record as a difference.
- State false stays when the key is absent (never a fake 0).
- VM: the runner GPU is "Apple Paravirtual device" (arm64) [V: 06-RESEARCH / 06 summaries]; whether PerformanceStatistics exists there is unknown; Intel runners may have no usable GPU. CI print: `ioreg -r -c IOAccelerator -l` and Metal name + registryID next to each IORegistryEntryID.

## 4. Network
- **Do not use NET_RT_IFLIST2 for counters.** For every process that is not an Apple platform binary XNU does `x = (uint32_t)P2ALIGN(x, 1024)` on ifi_ibytes and ifi_obytes: truncated to 32 bits (wraps at 4 GB) and rounded to 1 KiB [V: XNU bsd/net/rtsock.c:175-178 and ~2228-2237 (10002.1.13: ~2008)]. getifaddrs' if_data is 32-bit anyway.
- Use `sysctl {CTL_NET, PF_LINK, NETLINK_GENERIC, IFMIB_IFDATA, ifindex, IFDATA_GENERAL}` -> ifmibdata.ifmd_data (if_data64): copied without rounding or privilege check [V: XNU bsd/net/if_mib.c:~95-140, if.c:6266-6310; sysinfo unix/apple/macos/network.rs does exactly this, its issue #1378]. Index from if_nametoindex. No permission, microseconds. Same on both arches. Rate = delta / elapsed.
- Names: `SCNetworkInterfaceCopyAll` + GetBSDName + GetLocalizedDisplayName + GetInterfaceType [V: Stats Modules/Net/readers.swift:483-502]. It lists configured hardware-type interfaces ("Wi-Fi", "Ethernet", "Thunderbolt Bridge"), not lo0/awdl/utun [A]. Windows lists every PDH instance.
- Recommend the stored string "Wi-Fi (en0)" and matching on the BSD name: the display name is localized and `resolve_network_adapter` compares exact strings, so a language change would reselect [A].
- Order: put the primary interface first (SCDynamicStore "State:/Network/Global/IPv4" key "PrimaryInterface" [V: Stats readers.swift:115]) so the legacy auto-fill picks the active one. Bridges with no traffic are fine to list.
- Online: the existing DNS-resolve check is plain std and portable; move `online`/`resolve`/TCP fallback out of the cfg(windows) module; `Pinger::start` needs the mac arm [V: network.rs].
- ICMP works unprivileged: `socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP)` is registered, and attach is "Like rip_attach but without root privilege enforcement"; send allows ECHO/TSTAMP/MASKREQ [V: XNU bsd/netinet/in_proto.c:182-191, ip_icmp.c icmp_dgram_attach/send]. Differences from Windows code: (a) compute the ICMP checksum yourself (no in_cksum in icmp_dgram_send) [V source / A that nothing else adds it]; (b) replies arrive WITH the IP header (IP_STRIPHDR exists to remove it); keep it: it gives Ttl and the DF bit for "Fragment"; (c) every ICMP socket sees incoming ICMP; `connect()` the socket (rip_input filters by inp_faddr [V: raw_ip.c]) and match id + sequence; (d) IP_TTL and IP_DONTFRAG are accepted socket options [V: icmp_dgram_ctloutput]. TCP port 80 fallback is unchanged.
- Pinging public hosts does not involve Local Network privacy [A].
- VM: GitHub runners may drop outbound ICMP [A]. CI print: echo to 127.0.0.1 (proves socket, checksum, parsing) and to 1.1.1.1; ifmib vs NET_RT_IFLIST2 counters side by side; the SCNetworkInterface list.

## 5. Storage
- Volumes: `getfsstat(buf, size, MNT_NOWAIT)`; skip `MNT_DONTBROWSE` (0x00100000) [V: XNU bsd/sys/mount.h:330; libc has the constant]. That hides /System/Volumes/{VM,Preboot,Update,Data...} [A: CI prints `mount`]. "/" (sealed system) shares the APFS container's free space with Data, so size - free is the container's use [A]. MNT_NOWAIT avoids hanging on a dead share.
- Available: `NSURLVolumeAvailableCapacityForImportantUsageKey` (counts purgeable space, what Finder shows), fall back to `volumeAvailableCapacityKey` / f_bavail when 0 or absent [V: sysinfo unix/apple/disk.rs get_available_volume_space; Apple doc foundation/checking-volume-storage-capacity]. It can be 0 on external volumes [C: github.com/Lakr233/vphone-cli/pull/672]. For network volumes use statfs only [A: avoids blocking]. Keep the 10 s drive cache.
- Field mapping [A]: Name/Caption = mount point; DriveType 3 local, 2 if MNT_REMOVABLE/ejectable, 4 if not MNT_LOCAL (Windows lists mapped network drives, so keep them); MediaType 12 fixed / 11 removable; FileSystem = f_fstypename; VolumeName = volumeNameKey; VolumeSerialNumber = volumeUUIDStringKey; MaximumComponentLength = pathconf(_PC_NAME_MAX); Description "Local Disk"-style English; Compressed, SupportsDiskQuotas, SupportsFileBasedCompression false unless a real source is chosen (decide in the plan; "never faked").
- Rates: IOKit class "IOBlockStorageDriver", property "Statistics", keys "Bytes (Read)", "Bytes (Write)" (cumulative); name from the child IOMedia "BSD Name" [V: fastfetch diskio_apple.c; Stats Modules/Disk/readers.swift:256-263]. PhysicalDrivers = one per disk plus "_Total". Per-volume rates do not exist in this API: LogicalDrivers = "_Total" only [A: recommendation]. No permission.
- TCC: Apple prompts on "the first time your app tries to access a file on a removable volume" [V: developer.apple.com/documentation/bundleresources/information-property-list/nsremovablevolumesusagedescription]. statfs/lstat on the mount point reportedly never reach tccd [C: measured in github.com/robotgamedevelopers/nexus/pull/931]. Whether NSURL capacity keys reach it: unknown. Never open or list a volume. CI: hdiutil-attach a dmg, run the reader, print `log show --predicate 'subsystem == "com.apple.TCC"' --last 1m`; a real USB stick and SMB share need a real Mac.

## 6. Battery
- The payload has 22 keys and **no health or cycle-count field**; only DesignVoltage is hardware detail [V: power.rs battery_snapshot]. AppleSmartBattery is not needed for any existing key.
- power/mac.rs already reads: present, AC/battery, percent, charging, Low Power Mode [V]. read_power_sources() is Unsupported off Windows [V: power.rs].
- Missing, all from the same IOPS dictionary [V: IOKitUser ps.subproj/IOPSKeys.h]: Name (kIOPSNameKey "Name"); EstimatedRunTime = kIOPSTimeToEmptyKey "Time to Empty" (minutes, -1 = still calculating); life_time_s (BatteryLifeTime, LifeRemaining) = that x 60 on battery, else -1. power/mac.rs's comment "IOKit gives no times the Windows fields mean" is wrong for this one. Status: "OK" when "BatteryHealth" is Good [A mapping]. FullLifetime: no source, stays -1.
- Win32 meanings [V: learn.microsoft.com/windows/win32/cimwin32prov/win32-battery]: Chemistry 6 Lithium-ion, 8 Lithium Polymer, 2 Unknown; DesignVoltage mV, "If the attribute is not supported, enter 0". IOKit has only the CURRENT "Voltage" (IOPM.h kIOPMPSVoltageKey) [V]: report DesignVoltage 0, not the current voltage. Chemistry: 2 (Unknown) unless a source is found [A].
- Windows flag also carries High (>66 %), Low (<33 %), Critical (<5 %) bits [V: learn.microsoft.com SYSTEM_POWER_STATUS]; mac.rs sets only Charging/0, so BatteryFlag/ChargeStatus differ unless derived from the percent. Recommend deriving them (same definition, real data).
- EnergySaverType: Some(1) "On" / Some(2) "Off" from Low Power Mode; PowerPlanType "Custom" [A].
- VM: no battery -> State false. Only a real MacBook shows the values (`ioreg -rn AppleSmartBattery`, `pmset -g batt`).

## 7. Date and time zone
- `clock_gettime(CLOCK_REALTIME)` + `libc::localtime_r`: tm_year+1900, tm_mon+1, tm_wday 0=Sunday, ms from tv_nsec. No permission, no allocation of note, same on both arches. Fills LocalTime (date.rs).
- A zone change while running is picked up: localtime_r -> tzset_basic -> notify_check of "com.apple.system.timezone" [V: Libc stdtime/FreeBSD/localtime.c:192, 1526-1535, 1605-1620, 1897-1900]; that Apple builds define NOTIFY_TZ is [A]. A set TZ variable overrides the system zone. Clock changes show at once. NSSystemTimeZoneDidChange is not needed.
- CI (sudo, throwaway): one process prints the time, `sudo systemsetup -settimezone Asia/Tokyo`, prints again.

## 8. Bios and Motherboard (D-17)
- Model identifier: `sysctl hw.model` ("Mac14,2") [V: sysinfo product.rs]. Marketing name: IODeviceTree:/product "product-name" (Apple silicon only) [V: fastfetch host_apple.c]; no payload key needs it.
- IOPlatformExpertDevice: "IOPlatformSerialNumber" (kIOPlatformSerialNumberKey), "manufacturer" ("Apple Inc."), "version" (board version), "board-id" (Intel) [V: fastfetch host_apple.c, board_apple.c; sysinfo motherboard.rs]. No permission or prompt. Device-tree values are often CFData (NUL-terminated), not CFString: handle both [V: sysinfo unix/apple/macos/system.rs get_io_platform_property].
- Firmware, arm64: IODeviceTree:/chosen "system-firmware-version" (fastfetch tries "iboot-stage-one-tag" first; looks like "iBoot-xxxxx.y.z"); vendor IODeviceTree:/ "manufacturer"; date IODeviceTree:/ "time-stamp". Intel: IODeviceTree:/rom "vendor", "version", "release-date" [V: fastfetch bios_apple.c]. 06-RESEARCH's "firmware-version" on arm64 is iOS only there.
- Mapping: Bios.SerialNumber = serial; Name, Version, Caption, Description = firmware version [A, Windows fills all four with firmware text]; ReleaseDate: WMI gives CIM_DATETIME "yyyymmddHHMMSS.ffffff+000", so convert or leave empty (the raw formats differ per arch) [A]; CurrentLanguage "".
- Motherboard: keep the existing builder: Name = "{Manufacturer} {Product}" [V: wmi_info.rs motherboard_payload], Product = hw.model. (06-RESEARCH says Name = model identifier; the builder gives "Apple Inc. Mac14,2".)
- VM: model "VirtualMac2,1"-like on arm64, serial may be odd or "0" [A/C]. CI print: `ioreg -d2 -c IOPlatformExpertDevice`, `ioreg -p IODeviceTree -n chosen -r`, `-n rom`, `-n product`, `sysctl hw`; do not log real serials from a user machine.

## 9. Process list (D-14, D-46)
- `proc_listallpids` then `proc_pidpath` per pid; take the basename. Works for all users without permission: listing has no same-user check and PROC_PIDPATHINFO is in the NO_CHECK_SAME_USER set [V: XNU bsd/kern/proc_info.c:375, 2227-2240; MACF sandbox policy aside]. Call shape: sysinfo unix/apple/macos/process.rs get_proc_list [V].
- Not usable: KERN_PROCARGS2 is refused for other users (kern_sysctl.c:1330-1340) [V]; p_comm (KERN_PROC) is 16 chars [A]. proc_pidpath can fail for a replaced or deleted executable: skip.
- Cost: 500-900 pids x one vnode-path lookup, a few ms per 2 s poll [A]; CI prints the time.
- Bundle ids: recommend matching executable names only (NSWorkspace sees just this user's apps, misses daemons, and updates only with a main run loop [A]). For generic names ("player", "emulator", "service") match a path suffix such as "Genymotion.app/Contents/MacOS/player.app/Contents/MacOS/player". D-46 says "executable name or bundle id": this stays within it.
- The match helper is in crates/sucrose-core/src/process_lists.rs (`matched`, whole name, ASCII case-insensitive); mac lists belong there.

Names read this run from the vendors' current installers (CFBundleExecutable / Info.plist / launchd plists; URLs from formulae.brew.sh/api/cask/<token>.json) = [V]:

| Product | Executables | Bundle id | Note |
|---|---|---|---|
| AnyDesk 9.8.2 | AnyDesk | com.philandro.anydesk | one binary for UI and service |
| TeamViewer 15.85.6 | TeamViewer, TeamViewer_Desktop_Proxy | com.teamviewer.TeamViewer | TeamViewer_Service is only named in install scripts [A] |
| RustDesk 1.5.5 | RustDesk (also "service": too generic, do not list) | com.carriez.rustdesk | |
| Splashtop Streamer 3.8.6.6 | Splashtop Streamer, SRStreamerDaemon | com.splashtop.Splashtop-Streamer | |
| Splashtop Business 3.8.6.0 | Splashtop Business | com.splashtop.stb.macosx | viewer |
| Chrome Remote Desktop 159 | remoting_me2me_host, remoting_me2me_host_service, remoting_agent_process_broker, remote_assistance_host | com.google.chromeremotedesktop.me2me-host | "chrome_remote_desktop_host" does not exist on macOS |
| RealVNC Server 7.20 | vncserver (/Library/vnc), vncagent, vncserverui, vncserver_service | com.realvnc.vncagent ... | |
| RealVNC Connect 8.7 (new name) | rvncconnect, rvncserver, rvncagent, rvncserverui | com.realvnc.rvncconnect | missing from the proposal |
| TigerVNC 1.16.2 | vncviewer | com.tigervnc.tigervnc | |
| TurboVNC 3.3.3 | TurboVNC Viewer | - | |
| Windows App 11.4.5 | Windows App | com.microsoft.rdc.macos | |
| Parallels Client 19.4.3 | Parallels Client | com.2X.Client.Mac | |
| Jump Desktop / Connect | Jump Desktop; JumpConnect | com.p5sys.jump.mac.viewer.web | the host is JumpConnect, not "Jump Desktop Connect" |
| LogMeIn Client | LogMeIn Client | com.logmein.ignition | |
| NoMachine 10.3 | nxplayer, nxserver, nxnode, nxrunner, nxdock | - | |
| Parsec; Screens Connect (not in list) | parsecd; Screens Connect | tv.parsec.www; com.edovia.Screens-Connect | candidates |
| Parallels Desktop 27 | prl_client_app, prl_vm_app, prl_macvm_app, prl_disp_service | com.parallels.desktop.console, com.parallels.vm, com.parallels.macvm | "Parallels Desktop" is not an executable; prl_macvm_app missing |
| UTM 5.0.9 | UTM, QEMUHelper, QEMULauncher, QEMURenderServer | com.utmapp.UTM | QEMULauncher missing |
| VirtualBox 7.2.24 | VirtualBox, VirtualBoxVM, VBoxHeadless, VBoxSVC | org.virtualbox.app.* | |
| Android emulator (dl.google.com zip) | emulator, qemu-system-aarch64, qemu-system-aarch64-headless, qemu-system-armel(-headless) | - | x86_64 names [A] |
| Genymotion 3.12 | genymotion, gmtool, player, qemu-system-x86_64 | com.genymobile.GenymotionEmulator (player) | |
| VirtualBuddy 2.2.1 | VirtualBuddy | codes.rambo.VirtualBuddy | |

Still [A]: VMware Fusion (vmware-vmx, "VMware Fusion", com.vmware.fusion), BlueStacks, NoxPlayer (app is NoxAppPlayer.app [C cask]), com.apple.Virtualization.VirtualMachine, Apple "Screen Sharing", ARDAgent, "Remote Desktop", ScreenConnect, connectwisecontrol, GoToMyPC, Zoho Assist, RemotePC, xfreerdp. MuMu Player (MuMuPlayer.app, com.netease.mumu.nemux [C cask]) is a popular mac emulator not listed. CI can settle the Apple ones: `ls` ARDAgent.app, "Screen Sharing.app", screensharingd.bundle and Virtualization.framework XPCServices MacOS folders.

**Rule behaviour the maintainer should see:** daemons run permanently once installed or enabled (prl_disp_service, remoting_me2me_host*, vncserver/rvncserver, nxserver/nxnode, SRStreamerDaemon, JumpConnect, AnyDesk service, TeamViewer agent, ARDAgent when Remote Management is on) [V: launchd plists in the Chrome, RealVNC, NoMachine and Parallels installers; A that each stays running, and A for the others], so the rule would be true all the time. Windows legacy has the same trait for installed services (anydesk.exe, vmware-authd.exe), but on macOS recommend leaving out pure idle daemons (prl_disp_service first, VBoxSVC only if seen idle) and letting the maintainer confirm, since D-46 locks the list.

## 10. Incoming Screen Sharing
- Signal (as D-46): a process `screensharingd` AND an ESTABLISHED TCP pcb with local port 5900. Read the table only when the process is present.
- `sysctlbyname("net.inet.tcp.pcblist_n")`: no privilege check [V: XNU bsd/netinet/tcp_subr.c tcp_pcblist_n, in_pcblist.c get_pcblist_n]; netstat uses it [V: network_cmds netstat.tproj/inet.c:237-312]. Returns other users' and root's sockets. Cost: a copy of the whole TCP table, takes the pcbinfo lock: once per 2 s is fine [A].
- Layout (PRIVATE headers, declare by hand; `#pragma pack(4)`): header xinpgen (first u32 = its length, 24 bytes), then items each starting {u32 len, u32 kind}, advance by len rounded up to 8; stop when len <= sizeof(xinpgen) [V: inet.c:284-290]. Per connection the kinds are XSO_SOCKET 1, RCVBUF 2, SNDBUF 4, STATS 8, INPCB 0x10, TCPCB 0x20 [V: socketvar.h:487-492]; collect until all six.
- Offsets (computed with gcc from the XNU definitions): xinpcb_n inp_lport @18 (u16, network byte order), inp_fport @16, inp_vflag @44; xtcpcb_n t_state @36; TCPS_ESTABLISHED = 4 [V: tcp_fsm.h:80].
- Stability: xinpcb_n, xsocket_n, xtcpcb_n are identical in xnu-10002.1.13 and 12377.121.6 [V: diff]. Still check each item's len before reading; IPv4 and IPv6 both use lport.
- screensharingd is started by launchd on demand (launchd owns the 5900 socket) [C: forums.macrumors.com/threads/...2487003, search summary]. High Performance mode still opens TCP 5900 [A]. A third-party VNC server or an SSH-tunnelled session on 5900 also matches the port; the process test filters the former.
- Better public signal: none found; Apple DTS reportedly knows no supported way [C: developer.apple.com/forums/thread/667549, search summary]. ScreensharingAgent as a marker: unconfirmed [A].
- CI: own listener on 5900 (or another port for the parser test) plus a client; print the parsed rows beside `netstat -anv -p tcp`; then `sudo launchctl enable/bootstrap system /System/Library/LaunchDaemons/com.apple.screensharing.plist`, connect with `nc 127.0.0.1 5900` and print `ps -axo pid,user,comm | grep -i screenshar` (SIP off; may or may not be allowed by TCC).

## Open (needs a real Mac or a CI print)
1. registryID == IOAccelerator entry id; PerformanceStatistics on real Apple/Intel/AMD GPUs (AMD/Intel Mac GPUs cannot be seen anywhere we have).
2. Used-memory figure against Activity Monitor.
3. TCC prompt for capacity queries on removable and network volumes.
4. Which processes run during a real incoming Screen Sharing session.
5. The [A] process names; which listed daemons run when idle.
6. Battery values and Chemistry on a MacBook.
