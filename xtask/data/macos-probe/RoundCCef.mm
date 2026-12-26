// RoundCCef.mm: the throwaway CEF probe of Round C (plan 06-31, 06-CONTEXT D-55, D-57).
//
// It answers, on the GitHub-hosted macOS images, whether CEF starts in the layout Sucrose plans to ship: a plain
// program that is no bundle, a small side bundle that holds the framework and one helper app, the external message
// pump on the main run loop, the mock keychain, Cast discovery off (no local network question), and the browser as a
// child view of a desktop-level window. A green WebGL canvas in the page is the control for WebGL pictures. It is not
// product code, it is not built by Cargo and it is not a flag of any Sucrose binary. Only
// .github/workflows/macos-probe.yml compiles it (clang++ against libcef_dll_wrapper of the pinned CEF) and runs it:
// one process per check, each under a time limit.
//
//     round-c-cef host <side bundle> <page>      start CEF, load the page, facts and pictures, close, shut down
//     round-c-cef covered <side bundle> <page>   the page uncovered, half and fully covered by another process
//     round-c-cef end <side bundle> <page>       start a second host, SIGKILL it and time the end of its helpers
//     round-c-cef stay <side bundle> <page>      the host that "end" kills; it prints no result
//     round-c-cef media <side bundle> <page> [made-up]
//                                                a page asks for the microphone, the camera and the screen (plan 06-53,
//                                                06-CONTEXT D-61): what the permission handler is called with, and what the
//                                                page gets. "made-up" gives Chromium its own made-up devices
//     <helper app> --type=...                    a Chromium child process
//
// The program writes <page> itself and serves it as https://sucrose.probe/index.html, so that the page has cookies.
// With ROUND_C_APP=after the application class is made after the framework is loaded instead of before it.
//
// Output: exactly one JSON object on stdout (keys "check", "ok", "words" and the facts), notes on stderr. Every fact is
// also written at once to the file named by ROUND_C_PARTIAL, so that a check that is killed or crashes leaves what it
// had. Pictures and CEF's log go into the working directory. A check never waits for input. "ok" says that the check
// ran to its end, not that the answer is yes. The helper processes seen are listed in cef-helpers.pids beside the
// side bundle.

#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <objc/runtime.h>

#include <dlfcn.h>
#include <libproc.h>
#include <mach-o/dyld.h>
#include <sys/stat.h>
#include <sys/sysctl.h>
#include <unistd.h>

#include <climits>
#include <cmath>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "include/cef_app.h"
#include "include/cef_browser.h"
#include "include/cef_client.h"
#include "include/cef_cookie.h"
#include "include/cef_permission_handler.h"
#include "include/cef_scheme.h"
#include "include/cef_stream.h"
#include "include/wrapper/cef_library_loader.h"
#include "include/wrapper/cef_stream_resource_handler.h"

// What the CEF handlers below hand to the rest of the program.
static void probeSchedule(int64_t delay);
static void probeContextReady();
static void probeConsole(const std::string& message);
static void probeLoaded(const std::string& url, int status);
static void probeLoadError(int code, const std::string& text);
static void probeDoClose(void* view);
static void probeClosed();
static void probeTerminated(int status, int code);
static void probeMediaAsked(uint32_t requested, bool cancelled);

// Set by main for the check "media", before CEF starts. The other checks leave both off.
static bool gMediaCheck = false;
static bool gMadeUp = false;

// ---- CEF classes (begin) ----

class ProbeApp : public CefApp, public CefBrowserProcessHandler {
 public:
  ProbeApp() = default;

  CefRefPtr<CefBrowserProcessHandler> GetBrowserProcessHandler() override { return this; }

  void OnBeforeCommandLineProcessing(const CefString& process_type,
                                     CefRefPtr<CefCommandLine> command_line) override {
    command_line->AppendSwitch("use-mock-keychain");
    command_line->AppendSwitchWithValue("autoplay-policy", "no-user-gesture-required");
    command_line->AppendSwitch("no-sandbox");
    // Cast discovery looks for devices on the local network, which macOS asks the user about.
    std::string disabled = command_line->GetSwitchValue("disable-features").ToString();
    disabled += disabled.empty() ? "" : ",";
    disabled += "MediaRouter,DialMediaRouteProvider";
    if (gMediaCheck) {
      // Chromium's own DNS client made macOS ask about the local network on the arm64 images in Round C.
      disabled += ",AsyncDns";
    }
    command_line->AppendSwitchWithValue("disable-features", disabled);
    if (gMadeUp) {
      // Made-up devices only. use-fake-ui-for-media-stream would answer in place of the permission handler.
      command_line->AppendSwitch("use-fake-device-for-media-stream");
    }
  }

  void OnContextInitialized() override { probeContextReady(); }

  // May be called on any thread.
  void OnScheduleMessagePumpWork(int64_t delay_ms) override { probeSchedule(delay_ms); }

 private:
  IMPLEMENT_REFCOUNTING(ProbeApp);
};

class ProbeClient : public CefClient,
                    public CefDisplayHandler,
                    public CefLoadHandler,
                    public CefLifeSpanHandler,
                    public CefPermissionHandler,
                    public CefRequestHandler {
 public:
  ProbeClient() = default;

  CefRefPtr<CefDisplayHandler> GetDisplayHandler() override { return this; }
  CefRefPtr<CefLoadHandler> GetLoadHandler() override { return this; }
  CefRefPtr<CefLifeSpanHandler> GetLifeSpanHandler() override { return this; }
  CefRefPtr<CefRequestHandler> GetRequestHandler() override { return this; }

  // Only the check "media" answers permission requests; without a handler the default of the Alloy style stands.
  CefRefPtr<CefPermissionHandler> GetPermissionHandler() override {
    if (!gMediaCheck) {
      return nullptr;
    }
    return this;
  }

  // Refuses whatever asks for the screen, else allows exactly what was asked for.
  bool OnRequestMediaAccessPermission(CefRefPtr<CefBrowser> browser,
                                      CefRefPtr<CefFrame> frame,
                                      const CefString& requesting_origin,
                                      uint32_t requested_permissions,
                                      CefRefPtr<CefMediaAccessCallback> callback) override {
    const uint32_t desktop =
        CEF_MEDIA_PERMISSION_DESKTOP_AUDIO_CAPTURE | CEF_MEDIA_PERMISSION_DESKTOP_VIDEO_CAPTURE;
    const bool cancel = (requested_permissions & desktop) != 0;
    probeMediaAsked(requested_permissions, cancel);
    if (cancel) {
      callback->Cancel();
    } else {
      callback->Continue(requested_permissions);
    }
    return true;
  }

  bool OnConsoleMessage(CefRefPtr<CefBrowser> browser,
                        cef_log_severity_t level,
                        const CefString& message,
                        const CefString& source,
                        int line) override {
    probeConsole(message.ToString());
    return true;
  }

  void OnLoadEnd(CefRefPtr<CefBrowser> browser, CefRefPtr<CefFrame> frame, int httpStatusCode) override {
    if (frame->IsMain()) {
      probeLoaded(frame->GetURL().ToString(), httpStatusCode);
    }
  }

  void OnLoadError(CefRefPtr<CefBrowser> browser,
                   CefRefPtr<CefFrame> frame,
                   cef_errorcode_t errorCode,
                   const CefString& errorText,
                   const CefString& failedUrl) override {
    probeLoadError(static_cast<int>(errorCode), errorText.ToString());
  }

  // The wallpaper browser is a child view of a window without a close button: the program removes the view itself,
  // as CefHost::close destroys the browser window on Windows.
  bool DoClose(CefRefPtr<CefBrowser> browser) override {
    probeDoClose(browser->GetHost()->GetWindowHandle());
    return true;
  }

  void OnBeforeClose(CefRefPtr<CefBrowser> browser) override { probeClosed(); }

  void OnRenderProcessTerminated(CefRefPtr<CefBrowser> browser,
                                 cef_termination_status_t status,
                                 int error_code,
                                 const CefString& error_string) override {
    probeTerminated(static_cast<int>(status), error_code);
  }

 private:
  IMPLEMENT_REFCOUNTING(ProbeClient);
};

class PageFactory : public CefSchemeHandlerFactory {
 public:
  explicit PageFactory(const std::string& page) : page_(page) {}

  CefRefPtr<CefResourceHandler> Create(CefRefPtr<CefBrowser> browser,
                                       CefRefPtr<CefFrame> frame,
                                       const CefString& scheme_name,
                                       CefRefPtr<CefRequest> request) override {
    // The reader keeps its own copy of the data.
    CefRefPtr<CefStreamReader> reader =
        CefStreamReader::CreateForData(const_cast<char*>(page_.data()), page_.size());
    return new CefStreamResourceHandler("text/html", reader);
  }

 private:
  std::string page_;
  IMPLEMENT_REFCOUNTING(PageFactory);
};

static void fillSettings(CefSettings& settings,
                         const std::string& framework,
                         const std::string& side,
                         const std::string& helper,
                         const std::string& cache,
                         const std::string& log) {
  settings.no_sandbox = true;
  settings.external_message_pump = true;
  settings.multi_threaded_message_loop = false;
  settings.persist_session_cookies = true;
  settings.log_severity = LOGSEVERITY_INFO;
  CefString(&settings.framework_dir_path) = framework;
  CefString(&settings.main_bundle_path) = side;
  CefString(&settings.browser_subprocess_path) = helper;
  CefString(&settings.root_cache_path) = cache;
  CefString(&settings.cache_path) = cache;
  CefString(&settings.log_file) = log;
}

static CefRefPtr<CefBrowser> makeBrowser(void* parent, int width, int height, CefRefPtr<CefClient> client,
                                         const std::string& url) {
  CefWindowInfo info;
  info.SetAsChild(parent, CefRect(0, 0, width, height));
  info.runtime_style = CEF_RUNTIME_STYLE_ALLOY;
  CefBrowserSettings settings;
  settings.background_color = CefColorSetARGB(255, 0, 0, 0);
  return CefBrowserHost::CreateBrowserSync(info, client, url, settings, nullptr, nullptr);
}

// ---- CEF classes (end) ----

// ---- the report ----

static NSMutableDictionary* gFacts = nil;
static NSMutableDictionary* gWords = nil;
static NSString* gPartial = nil;
static bool gPrinted = false;
static int gResultFd = 1;

static void note(NSString* line) {
  // Unbuffered, so the notes survive a kill.
  fprintf(stderr, "%s\n", line.UTF8String);
  fflush(stderr);
}

static NSData* jsonLine(NSDictionary* facts) {
  NSData* data = nil;
  if ([NSJSONSerialization isValidJSONObject:facts]) {
    data = [NSJSONSerialization dataWithJSONObject:facts options:NSJSONWritingSortedKeys error:nil];
  }
  if (!data) {
    data = [@"{\"check\":\"unserialisable\",\"ok\":false}" dataUsingEncoding:NSUTF8StringEncoding];
  }
  NSMutableData* line = [data mutableCopy];
  [line appendBytes:"\n" length:1];
  return line;
}

static void writePartial(void) {
  if (!gPartial) {
    return;
  }
  NSMutableDictionary* copy = [gFacts mutableCopy];
  copy[@"ok"] = @NO;
  copy[@"partial"] = @YES;
  [jsonLine(copy) writeToFile:gPartial atomically:YES];
}

static void setFact(NSString* key, id value) {
  @synchronized(gFacts) {
    gFacts[key] = value ? value : NSNull.null;
    note([NSString stringWithFormat:@"%@ = %@", key, gFacts[key]]);
    writePartial();
  }
}

static void setWord(NSString* key, id value) {
  @synchronized(gFacts) {
    gWords[key] = value ? value : @"unknown";
    gFacts[@"words"] = [gWords copy];
    note([NSString stringWithFormat:@"word %@ = %@", key, gWords[key]]);
    writePartial();
  }
}

// Prints the one JSON object of the check, once.
static void emit(BOOL ok) {
  @synchronized(gFacts) {
    if (gPrinted) {
      return;
    }
    gPrinted = true;
    gFacts[@"ok"] = @(ok);
    NSData* line = jsonLine(gFacts);
    if (write(gResultFd, line.bytes, line.length) < 0) {
      note(@"the result could not be written");
    }
  }
}

static double rounded(double value) {
  return round(value * 100) / 100;
}

static double now(void) {
  return NSProcessInfo.processInfo.systemUptime;
}

static NSString* ownExecutable(void) {
  char buffer[PATH_MAX];
  uint32_t size = sizeof(buffer);
  if (_NSGetExecutablePath(buffer, &size) != 0) {
    return @"";
  }
  return [NSString stringWithUTF8String:buffer];
}

// ---- helper processes ----

// The path a process was started with and its arguments, as the kernel keeps them.
static bool processArguments(pid_t pid, std::string& path, std::vector<std::string>& arguments) {
  int limit = 0;
  size_t length = sizeof(limit);
  int maximum[2] = {CTL_KERN, KERN_ARGMAX};
  if (sysctl(maximum, 2, &limit, &length, nullptr, 0) != 0 || limit <= 0) {
    return false;
  }
  std::vector<char> buffer(static_cast<size_t>(limit));
  size_t size = buffer.size();
  int mib[3] = {CTL_KERN, KERN_PROCARGS2, pid};
  if (sysctl(mib, 3, buffer.data(), &size, nullptr, 0) != 0 || size <= sizeof(int)) {
    return false;
  }
  int count = 0;
  memcpy(&count, buffer.data(), sizeof(count));
  const char* at = buffer.data() + sizeof(count);
  const char* end = buffer.data() + size;
  path.assign(at, strnlen(at, static_cast<size_t>(end - at)));
  at += path.size();
  while (at < end && *at == '\0') {
    at++;
  }
  for (int i = 0; i < count && at < end; i++) {
    std::string argument(at, strnlen(at, static_cast<size_t>(end - at)));
    at += argument.size() + 1;
    arguments.push_back(argument);
  }
  return true;
}

static std::vector<pid_t> helperPids(void) {
  std::vector<pid_t> found;
  int count = proc_listallpids(nullptr, 0);
  if (count <= 0) {
    return found;
  }
  std::vector<pid_t> pids(static_cast<size_t>(count) + 256);
  count = proc_listallpids(pids.data(), static_cast<int>(pids.size() * sizeof(pid_t)));
  for (int i = 0; i < count && i < static_cast<int>(pids.size()); i++) {
    pid_t pid = pids[static_cast<size_t>(i)];
    std::string path;
    std::vector<std::string> arguments;
    if (pid <= 0 || pid == getpid() || !processArguments(pid, path, arguments)) {
      continue;
    }
    const char* marker = "Sucrose Helper.app/";
    // CEF resolves a linked helper to the program itself, which then runs as a child with a --type.
    bool resolved = false;
    if (!arguments.empty() && arguments[0] == ownExecutable().UTF8String) {
      for (const std::string& argument : arguments) {
        resolved = resolved || argument.rfind("--type=", 0) == 0;
      }
    }
    if (resolved || path.find(marker) != std::string::npos ||
        (!arguments.empty() && arguments[0].find(marker) != std::string::npos)) {
      found.push_back(pid);
    }
  }
  return found;
}

static NSString* gPidFile = nil;
static NSMutableSet* gRecorded = nil;

// Every helper seen is written down, so that the workflow can end the ones a crashed check leaves.
static void recordHelpers(const std::vector<pid_t>& pids) {
  @synchronized(gRecorded) {
    for (pid_t pid : pids) {
      if ([gRecorded containsObject:@(pid)]) {
        continue;
      }
      [gRecorded addObject:@(pid)];
      FILE* file = fopen(gPidFile.fileSystemRepresentation, "a");
      if (file) {
        fprintf(file, "%d\n", pid);
        fclose(file);
      }
    }
  }
}

static NSArray* helperFacts(const std::vector<pid_t>& pids) {
  NSMutableArray* list = [NSMutableArray array];
  for (pid_t pid : pids) {
    std::string path;
    std::vector<std::string> arguments;
    if (!processArguments(pid, path, arguments)) {
      continue;
    }
    char name[256] = {0};
    proc_name(pid, name, sizeof(name));
    char executable[PROC_PIDPATHINFO_MAXSIZE] = {0};
    proc_pidpath(pid, executable, sizeof(executable));
    std::string type = "none";
    std::string sub;
    for (const std::string& argument : arguments) {
      if (argument.rfind("--type=", 0) == 0) {
        type = argument.substr(7);
      }
      if (argument.rfind("--utility-sub-type=", 0) == 0) {
        sub = argument.substr(19);
      }
    }
    NSRunningApplication* application = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
    NSString* dock = @"no application";
    if (application) {
      dock = application.activationPolicy == NSApplicationActivationPolicyRegular ? @"in the Dock" : @"not in the Dock";
    }
    [list addObject:@{
      @"pid" : @(pid),
      @"name" : @(name),
      @"executable" : [@(executable) lastPathComponent],
      @"type" : @(type.c_str()),
      @"sub_type" : @(sub.c_str()),
      @"bundle" : application.bundleIdentifier ? application.bundleIdentifier : @"none",
      @"dock" : dock,
    }];
  }
  return list;
}

// Waits for the helpers to end and ends the ones that are left. Returns how many were left.
static int endHelpers(double patience) {
  double limit = now() + patience;
  std::vector<pid_t> left = helperPids();
  while (!left.empty() && now() < limit) {
    [NSThread sleepForTimeInterval:0.1];
    left = helperPids();
  }
  for (pid_t pid : left) {
    kill(pid, SIGKILL);
  }
  return static_cast<int>(left.size());
}

// ---- windows of other processes ----

static NSArray* onScreenWindows(void) {
  CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID);
  NSArray* windows = CFBridgingRelease(list);
  return windows ? windows : @[];
}

static NSMutableSet* gDialogs = nil;
static NSMutableSet* gOwners = nil;
static NSMutableSet* gNotices = nil;
static int gSamples = 0;

// The windows of the processes that draw a keychain question. Owner names only; no window title is read.
static void sampleDialogs(void) {
  for (NSDictionary* window in onScreenWindows()) {
    NSString* owner = window[(__bridge NSString*)kCGWindowOwnerName];
    if (!owner) {
      continue;
    }
    bool dialog = [owner isEqualToString:@"SecurityAgent"] || [owner isEqualToString:@"CoreAuthUI"];
    @synchronized(gDialogs) {
      [gOwners addObject:owner];
      if (dialog) {
        [gDialogs addObject:[NSString stringWithFormat:@"%@ at layer %@", owner,
                                                       window[(__bridge NSString*)kCGWindowLayer]]];
      }
      // The process that draws the privacy questions, such as the one about the local network.
      if ([owner isEqualToString:@"UserNotificationCenter"]) {
        [gNotices addObject:window[(__bridge NSString*)kCGWindowNumber]];
      }
    }
  }
  @synchronized(gDialogs) {
    gSamples++;
  }
}

static NSSet* gNoticesBefore = nil;

static void reportDialogs(NSSet* before) {
  NSArray* seen = nil;
  NSArray* owners = nil;
  int samples = 0;
  @synchronized(gDialogs) {
    seen = gDialogs.allObjects;
    owners = [gOwners.allObjects sortedArrayUsingSelector:@selector(compare:)];
    samples = gSamples;
  }
  NSMutableSet* fresh = [NSMutableSet setWithArray:seen];
  [fresh minusSet:before];
  setFact(@"dialog_windows", seen);
  setFact(@"window_owners_seen", owners);
  setFact(@"window_samples", @(samples));
  setWord(@"keychain", fresh.count == 0 ? @"silent" : @"asked");
  NSMutableSet* notices = nil;
  @synchronized(gDialogs) {
    notices = [gNotices mutableCopy];
  }
  [notices minusSet:gNoticesBefore];
  setWord(@"notice", notices.count == 0 ? @"none" : @"shown");
}

static NSSet* gDialogsBefore = nil;

// Looks during the whole run, on a thread of its own: a keychain question may block the main thread.
static void startWatcher(void) {
  sampleDialogs();
  @synchronized(gDialogs) {
    gDialogsBefore = [gDialogs copy];
    gNoticesBefore = [gNotices copy];
  }
  setFact(@"dialog_windows_before", gDialogsBefore.allObjects);
  reportDialogs(gDialogsBefore);
  [NSThread detachNewThreadWithBlock:^{
    NSUInteger reported = 0;
    for (int turn = 0;; turn++) {
      @autoreleasepool {
        sampleDialogs();
        NSUInteger count = 0;
        @synchronized(gDialogs) {
          count = gDialogs.count + gNotices.count;
        }
        if (count != reported) {
          reported = count;
          reportDialogs(gDialogsBefore);
        }
        if (turn % 5 == 0) {
          recordHelpers(helperPids());
        }
      }
      [NSThread sleepForTimeInterval:0.2];
    }
  }];
}

static void startWatchdog(double seconds, bool host) {
  [NSThread detachNewThreadWithBlock:^{
    [NSThread sleepForTimeInterval:seconds];
    note([NSString stringWithFormat:@"watchdog: the check did not finish in %g s", seconds]);
    setFact(@"watchdog", @YES);
    if (host) {
      // A host that ran into its time limit did not start, whatever it had reached.
      setFact(@"starts_before_limit", gWords[@"starts"]);
      setWord(@"starts", @"no");
    }
    reportDialogs(gDialogsBefore);
    endHelpers(0);
    emit(NO);
    _exit(3);
  }];
}

// ---- the application and its run loop ----

@interface ProbeApplication : NSApplication {
  BOOL handlingSendEvent_;
}
- (BOOL)isHandlingSendEvent;
- (void)setHandlingSendEvent:(BOOL)value;
@end

@implementation ProbeApplication
- (BOOL)isHandlingSendEvent {
  return handlingSendEvent_;
}

- (void)setHandlingSendEvent:(BOOL)value {
  handlingSendEvent_ = value;
}

- (void)sendEvent:(NSEvent*)event {
  BOOL was = handlingSendEvent_;
  handlingSendEvent_ = YES;
  [super sendEvent:event];
  handlingSendEvent_ = was;
}
@end

// The protocol as the runtime knows it, else one registered here with the same method.
static Protocol* knownOrMade(const char* name, Protocol* parent, SEL selector, const char* types,
                             NSMutableArray* made) {
  Protocol* protocol = objc_getProtocol(name);
  if (protocol) {
    return protocol;
  }
  protocol = objc_allocateProtocol(name);
  if (!protocol) {
    return nil;
  }
  if (selector) {
    protocol_addMethodDescription(protocol, selector, types, YES, YES);
  }
  if (parent) {
    protocol_addProtocol(protocol, parent);
  }
  objc_registerProtocol(protocol);
  [made addObject:@(name)];
  return protocol;
}

static void pump(double seconds) {
  double limit = now() + seconds;
  do {
    @autoreleasepool {
      NSEvent* event = [NSApp nextEventMatchingMask:NSEventMaskAny
                                          untilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]
                                             inMode:NSDefaultRunLoopMode
                                            dequeue:YES];
      if (event) {
        [NSApp sendEvent:event];
      }
    }
  } while (now() < limit);
}

static bool pumpUntil(double seconds, BOOL (^condition)(void)) {
  double limit = now() + seconds;
  while (!condition()) {
    if (now() >= limit) {
      return false;
    }
    pump(0.1);
  }
  return true;
}

static void makeApplication(void) {
  [ProbeApplication sharedApplication];
  NSString* getter = [NSString stringWithFormat:@"%s@:", @encode(BOOL)];
  NSString* setter = [NSString stringWithFormat:@"v@:%s", @encode(BOOL)];
  NSMutableArray* made = [NSMutableArray array];
  Protocol* app = knownOrMade("CrAppProtocol", nil, @selector(isHandlingSendEvent), getter.UTF8String, made);
  Protocol* control =
      knownOrMade("CrAppControlProtocol", app, @selector(setHandlingSendEvent:), setter.UTF8String, made);
  Protocol* cef = knownOrMade("CefAppProtocol", control, nullptr, nullptr, made);
  if (app) {
    class_addProtocol([ProbeApplication class], app);
  }
  if (control) {
    class_addProtocol([ProbeApplication class], control);
  }
  if (cef) {
    class_addProtocol([ProbeApplication class], cef);
  }
  setFact(@"protocols_registered_here", made);
  [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
  [NSApp finishLaunching];
  pump(0.5);
}

// The external message pump, as cefclient drives it on macOS: a run loop timer for delayed work, at most 1/30 s apart.
static const int64_t kNoRequest = INT_MAX;
static const int64_t kLongestDelay = 1000 / 30;
static CFRunLoopTimerRef gTimer = nullptr;
static bool gPumpStopped = false;
static bool gWorking = false;
static bool gReentered = false;
static long gWorkCalls = 0;

static void scheduleWork(int64_t delay);

static void killTimer(void) {
  if (gTimer) {
    CFRunLoopTimerInvalidate(gTimer);
    CFRelease(gTimer);
    gTimer = nullptr;
  }
}

static void doWork(void) {
  if (gPumpStopped) {
    return;
  }
  if (gWorking) {
    gReentered = true;
    return;
  }
  gReentered = false;
  gWorking = true;
  CefDoMessageLoopWork();
  gWorking = false;
  gWorkCalls++;
  if (gReentered) {
    probeSchedule(0);
  } else if (!gTimer) {
    scheduleWork(kNoRequest);
  }
}

static void scheduleWork(int64_t delay) {
  if (gPumpStopped || (delay == kNoRequest && gTimer)) {
    return;
  }
  killTimer();
  if (delay <= 0) {
    doWork();
    return;
  }
  if (delay > kLongestDelay) {
    delay = kLongestDelay;
  }
  gTimer = CFRunLoopTimerCreateWithHandler(kCFAllocatorDefault, CFAbsoluteTimeGetCurrent() + delay / 1000.0, 0, 0, 0,
                                           ^(CFRunLoopTimerRef timer) {
                                             killTimer();
                                             doWork();
                                           });
  CFRunLoopAddTimer(CFRunLoopGetMain(), gTimer, kCFRunLoopCommonModes);
}

static void probeSchedule(int64_t delay) {
  dispatch_async(dispatch_get_main_queue(), ^{
    scheduleWork(delay);
  });
}

// ---- windows and pictures of the own process ----

static NSWindow* desktopWindow(NSRect frame) {
  NSWindow* window = [[NSWindow alloc] initWithContentRect:frame
                                                 styleMask:NSWindowStyleMaskBorderless
                                                   backing:NSBackingStoreBuffered
                                                     defer:NO];
  window.releasedWhenClosed = NO;
  window.level = CGWindowLevelForKey(kCGDesktopWindowLevelKey);
  window.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorStationary |
                              NSWindowCollectionBehaviorIgnoresCycle;
  window.ignoresMouseEvents = YES;
  window.opaque = YES;
  window.hasShadow = NO;
  window.backgroundColor = NSColor.blackColor;
  [window setFrame:frame display:YES];
  NSView* view = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, frame.size.width, frame.size.height)];
  view.wantsLayer = YES;
  window.contentView = view;
  return window;
}

// The window server's copy of one window of this process. CGWindowListCreateImage is not in the macOS 15 SDK any more,
// so it is looked up at run time (as crates/sucrose-platform/src/os_macos/hold.rs does). The caller releases it.
static CGImageRef ownWindowImage(NSInteger number) {
  typedef CGImageRef (*Create)(CGRect, uint32_t, uint32_t, uint32_t);
  Create create = reinterpret_cast<Create>(dlsym(RTLD_DEFAULT, "CGWindowListCreateImage"));
  if (!create) {
    return nullptr;
  }
  // kCGWindowListOptionIncludingWindow (8) with kCGWindowImageBoundsIgnoreFraming (1).
  return create(CGRectNull, 8, static_cast<uint32_t>(number), 1);
}

// The sRGB value (0...1) of the pixel at a fraction of an image, counted from its top left corner.
static NSArray* pixel(CGImageRef image, double x, double y) {
  CGRect spot = CGRectMake(floor(CGImageGetWidth(image) * x), floor(CGImageGetHeight(image) * y), 1, 1);
  CGImageRef single = CGImageCreateWithImageInRect(image, spot);
  if (!single) {
    return nil;
  }
  uint8_t bytes[4] = {0, 0, 0, 0};
  CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
  CGContextRef context =
      CGBitmapContextCreate(bytes, 1, 1, 8, 4, space, static_cast<CGBitmapInfo>(kCGImageAlphaPremultipliedLast));
  CGColorSpaceRelease(space);
  if (!context) {
    CGImageRelease(single);
    return nil;
  }
  CGContextDrawImage(context, CGRectMake(0, 0, 1, 1), single);
  CGContextRelease(context);
  CGImageRelease(single);
  return @[ @(rounded(bytes[0] / 255.0)), @(rounded(bytes[1] / 255.0)), @(rounded(bytes[2] / 255.0)) ];
}

static bool near(NSArray* read, double red, double green, double blue) {
  return read && fabs([read[0] doubleValue] - red) <= 0.25 && fabs([read[1] doubleValue] - green) <= 0.25 &&
         fabs([read[2] doubleValue] - blue) <= 0.25;
}

// "held" when the left half is red and the right half blue, "black" when a picture came without them, "none" when no
// picture came.
static NSString* pictureWord(CGImageRef image, NSString* key) {
  if (!image) {
    return @"none";
  }
  NSArray* left = pixel(image, 0.25, 0.4);
  NSArray* right = pixel(image, 0.75, 0.4);
  setFact([key stringByAppendingString:@"_left"], left);
  setFact([key stringByAppendingString:@"_right"], right);
  setFact([key stringByAppendingString:@"_size"],
          [NSString stringWithFormat:@"%zux%zu", CGImageGetWidth(image), CGImageGetHeight(image)]);
  return near(left, 1, 0, 0) && near(right, 0, 0, 1) ? @"held" : @"black";
}

// The same for the green WebGL canvas of the page; the two colours above it are read by pictureWord.
static NSString* webglWord(CGImageRef image, NSString* key) {
  if (!image) {
    return @"none";
  }
  NSArray* read = pixel(image, 0.5, 0.72);
  setFact([key stringByAppendingString:@"_webgl"], read);
  return near(read, 0, 1, 0) ? @"held" : @"black";
}

static void writePicture(CGImageRef image, NSString* name) {
  if (!image) {
    return;
  }
  NSBitmapImageRep* representation = [[NSBitmapImageRep alloc] initWithCGImage:image];
  NSData* data = [representation representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
  if (![data writeToFile:name atomically:YES]) {
    note([NSString stringWithFormat:@"%@ was not written", name]);
  }
}

static NSTask* startTask(NSString* program, NSArray* arguments, NSDictionary* environment) {
  NSTask* task = [[NSTask alloc] init];
  task.executableURL = [NSURL fileURLWithPath:program];
  task.arguments = arguments;
  task.standardOutput = [NSFileHandle fileHandleWithStandardError];
  if (environment) {
    task.environment = environment;
  }
  NSError* error = nil;
  if (![task launchAndReturnError:&error]) {
    note([NSString stringWithFormat:@"%@ did not start: %@", program.lastPathComponent, error]);
    return nil;
  }
  return task;
}

// One screencapture of the main display under its own time limit, cut to the window: a dialog nobody can click must
// not hang the check. The whole picture stays in the working directory under "name".
static CGImageRef screenImage(NSString* name, NSWindow* window) {
  [NSFileManager.defaultManager removeItemAtPath:name error:nil];
  NSTask* task = startTask(@"/usr/sbin/screencapture", @[ @"-x", @"-D", @"1", name ], nil);
  if (!task) {
    return nullptr;
  }
  if (!pumpUntil(12, ^BOOL {
        return !task.running;
      })) {
    kill(task.processIdentifier, SIGKILL);
    [task waitUntilExit];
    note(@"screencapture: timeout");
    return nullptr;
  }
  NSData* data = [NSData dataWithContentsOfFile:name];
  NSScreen* screen = NSScreen.screens.firstObject;
  if (!data || !screen) {
    note(@"screencapture: no picture");
    return nullptr;
  }
  // The image is owned by its representation, which may be released before the cut below.
  CGImageRef display = CGImageRetain([NSBitmapImageRep imageRepWithData:data].CGImage);
  if (!display) {
    return nullptr;
  }
  double scale = CGImageGetWidth(display) / screen.frame.size.width;
  NSRect frame = window.frame;
  CGRect cut = CGRectMake((NSMinX(frame) - NSMinX(screen.frame)) * scale,
                          (NSMaxY(screen.frame) - NSMaxY(frame)) * scale, frame.size.width * scale,
                          frame.size.height * scale);
  CGImageRef image = CGImageCreateWithImageInRect(display, cut);
  CGImageRelease(display);
  return image;
}

// ---- CEF in the side bundle ----

static CefRefPtr<CefApp> gApp;
static CefRefPtr<CefClient> gClient;
static CefRefPtr<CefBrowser> gBrowser;
static bool gContextReady = false;
static bool gLoadEnd = false;
static bool gClosed = false;
static double gStart = 0;
static int gReportNumber = 0;
static NSString* gWanted = nil;
static NSDictionary* gReport = nil;
// The request of the media page that runs now, and what the permission handler was called with during each.
static NSString* gAsking = nil;
static NSMutableDictionary* gAsked = nil;

static void probeContextReady() {
  gContextReady = true;
}

static void probeConsole(const std::string& message) {
  NSString* text = [NSString stringWithUTF8String:message.c_str()];
  if (!text || !gWanted || ![text hasPrefix:gWanted]) {
    note([NSString stringWithFormat:@"console: %@", text]);
    return;
  }
  NSData* data = [[text substringFromIndex:gWanted.length] dataUsingEncoding:NSUTF8StringEncoding];
  gReport = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
}

static void probeLoaded(const std::string& url, int status) {
  if (url.rfind("https://sucrose.probe/", 0) != 0) {
    return;
  }
  gLoadEnd = true;
  setFact(@"load_status", @(status));
  setFact(@"load_end_seconds", @(rounded(now() - gStart)));
}

static void probeLoadError(int code, const std::string& text) {
  setFact(@"load_error", [NSString stringWithFormat:@"%d %s", code, text.c_str()]);
}

static void probeDoClose(void* handle) {
  NSView* view = (__bridge NSView*)handle;
  dispatch_async(dispatch_get_main_queue(), ^{
    [view removeFromSuperview];
  });
}

static void probeClosed() {
  gClosed = true;
}

static void probeTerminated(int status, int code) {
  setFact(@"renderer_terminated", [NSString stringWithFormat:@"status %d, code %d", status, code]);
}

static void probeMediaAsked(uint32_t requested, bool cancelled) {
  NSString* name = gAsking ? gAsking : @"unasked";
  gAsked[name] = @{@"bits" : @(requested), @"answer" : cancelled ? @"cancelled" : @"continued"};
  setFact(@"handler_calls", [gAsked copy]);
}

static const char* const kPage = R"HTML(<!doctype html>
<html><body style="margin:0;display:flex;width:100vw;height:100vh;overflow:hidden">
<div style="flex:1;background:#f00"></div><div style="flex:1;background:#00f"></div>
<div id="box" style="position:fixed;left:0;bottom:0;color:#fff">counting</div>
<canvas id="gl" width="64" height="64" style="position:fixed;left:40%;top:60%;width:20%;height:25%"></canvas>
<script>
var raf = 0, interval = 0;
var cookieBefore = document.cookie;
document.cookie = 'probe=1; max-age=86400; Secure';
var renderer = 'none', context = 'none', gl = null;
try {
  var canvas = document.getElementById('gl');
  gl = canvas.getContext('webgl2');
  context = 'webgl2';
  if (!gl) { gl = canvas.getContext('webgl'); context = 'webgl1'; }
  if (gl) {
    var info = gl.getExtension('WEBGL_debug_renderer_info');
    renderer = String(gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER));
  } else {
    context = 'none';
  }
} catch (error) { renderer = 'none'; context = 'none'; }
function frame() {
  raf++;
  document.getElementById('box').textContent = raf;
  // The WebGL control: a flat green canvas, redrawn in every frame.
  if (gl) { gl.clearColor(0, 1, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT); }
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
setInterval(function () { interval++; }, 100);
function report(tag) {
  console.log('probe ' + tag + ' ' + JSON.stringify({raf: raf, interval: interval,
    visibility: document.visibilityState, now: performance.now(), renderer: renderer, context: context,
    cookieBefore: cookieBefore, cookie: document.cookie}));
}
</script></body></html>
)HTML";

// The page of the check "media": each request is started by the program and has 15 s, the one for getDisplayMedia by a
// click. Every track is stopped at once; no label and no device id is read.
static const char* const kMediaPage = R"HTML(<!doctype html>
<html><body style="margin:0;width:100vw;height:100vh;background:#333">
<script>
var results = {secure: window.isSecureContext, devices: typeof navigator.mediaDevices,
  visibility: document.visibilityState};
function ask(name, start) {
  var request;
  try { request = start(); } catch (error) { results[name] = error.name; return; }
  results[name] = 'waiting';
  var done = false;
  function finish(word) { if (!done) { done = true; results[name] = word; } }
  setTimeout(function () { finish('open'); }, 15000);
  request.then(function (stream) {
    var track = stream.getTracks()[0];
    var word = track ? 'track ' + track.readyState : 'no track';
    stream.getTracks().forEach(function (each) { each.stop(); });
    finish(word);
  }, function (error) { finish(error.name); });
}
function askAudio() { ask('audio', function () { return navigator.mediaDevices.getUserMedia({audio: true}); }); }
function askVideo() { ask('video', function () { return navigator.mediaDevices.getUserMedia({video: true}); }); }
function askDesktop() {
  ask('desktop', function () {
    return navigator.mediaDevices.getUserMedia({audio: false, video: {mandatory: {chromeMediaSource: 'desktop'}}});
  });
}
document.addEventListener('click', function () {
  results.clicked = true;
  ask('display', function () { return navigator.mediaDevices.getDisplayMedia({video: true}); });
});
function report(tag) { console.log('probe ' + tag + ' ' + JSON.stringify(results)); }
</script></body></html>
)HTML";

// What startCef writes and serves; the check "media" puts its own page here.
static const char* gPageText = kPage;

// Asks the page for its counters.
static NSDictionary* pageReport(void) {
  if (!gBrowser) {
    return @{};
  }
  CefRefPtr<CefFrame> frame = gBrowser->GetMainFrame();
  if (!frame) {
    return @{};
  }
  NSString* tag = [NSString stringWithFormat:@"r%d", ++gReportNumber];
  gReport = nil;
  gWanted = [NSString stringWithFormat:@"probe %@ ", tag];
  NSString* script = [NSString stringWithFormat:@"report('%@')", tag];
  frame->ExecuteJavaScript(script.UTF8String, frame->GetURL(), 0);
  if (!pumpUntil(5, ^BOOL {
        return gReport != nil;
      })) {
    note(@"no answer of the page in 5 s");
  }
  return gReport ? gReport : @{};
}

// Loads the framework out of the side bundle, makes the application, starts CEF and serves the page. The application is
// made before the framework is loaded unless ROUND_C_APP says "after".
static bool startCef(NSString* side, NSString* page, NSString* cache, char* argv[]) {
  NSString* html = [NSString stringWithUTF8String:gPageText];
  if (![html writeToFile:page atomically:YES encoding:NSUTF8StringEncoding error:nil]) {
    setFact(@"error", @"the page was not written");
    return false;
  }
  const char* order = getenv("ROUND_C_APP");
  bool after = order && strcmp(order, "after") == 0;
  setFact(@"application_made", after ? @"after the framework" : @"before the framework");
  if (!after) {
    makeApplication();
  }
  NSString* framework = [side stringByAppendingPathComponent:@"Contents/Frameworks/Chromium Embedded Framework.framework"];
  NSString* library = [framework stringByAppendingPathComponent:@"Chromium Embedded Framework"];
  NSString* helper =
      [side stringByAppendingPathComponent:@"Contents/Frameworks/Sucrose Helper.app/Contents/MacOS/Sucrose Helper"];
  struct stat status;
  if (lstat(helper.fileSystemRepresentation, &status) == 0) {
    setWord(@"form", S_ISLNK(status.st_mode) ? @"symlink" : @"copy");
  } else {
    setWord(@"form", @"missing");
  }
  double loading = now();
  int loaded = cef_load_library(library.fileSystemRepresentation);
  setFact(@"framework_loaded", @(loaded == 1));
  setFact(@"framework_load_seconds", @(rounded(now() - loading)));
  if (loaded != 1) {
    return false;
  }
  if (after) {
    makeApplication();
  }
  Protocol* protocol = objc_getProtocol("CefAppProtocol");
  setFact(@"conforms", @(protocol != nil && [NSApp conformsToProtocol:protocol]));
  setFact(@"is_probe_application", @([NSApp isKindOfClass:[ProbeApplication class]]));

  CefSettings settings;
  NSString* log = [NSFileManager.defaultManager.currentDirectoryPath
      stringByAppendingPathComponent:[NSString stringWithFormat:@"cef-%d.log", getpid()]];
  fillSettings(settings, framework.UTF8String, side.UTF8String, helper.UTF8String, cache.UTF8String, log.UTF8String);
  setFact(@"cef_log", log.lastPathComponent);
  gApp = new ProbeApp();
  // Only the program's name: the check's own arguments are not Chromium's.
  CefMainArgs arguments(1, argv);
  gStart = now();
  bool started = CefInitialize(arguments, settings, gApp, nullptr);
  setFact(@"started", @(started));
  setFact(@"initialize_seconds", @(rounded(now() - gStart)));
  if (!started) {
    setFact(@"exit_code", @(CefGetExitCode()));
    return false;
  }
  // CreateBrowserSync gives nothing before the context is ready.
  setFact(@"context_ready", @(pumpUntil(45, ^BOOL {
            return gContextReady;
          })));
  setFact(@"page_served", @(CefRegisterSchemeHandlerFactory("https", "sucrose.probe",
                                                              new PageFactory(std::string(gPageText)))));
  return true;
}

static bool openPage(NSWindow* window) {
  NSView* view = window.contentView;
  gClient = new ProbeClient();
  // CEF closes the browser when its view is deallocated, so nothing autoreleased may keep the view until the program
  // ends.
  @autoreleasepool {
    gBrowser = makeBrowser((__bridge void*)view, static_cast<int>(view.bounds.size.width),
                           static_cast<int>(view.bounds.size.height), gClient, "https://sucrose.probe/index.html");
  }
  setFact(@"browser_made", @(gBrowser.get() != nullptr));
  if (!gBrowser) {
    return false;
  }
  // The load end has 60 s from the start of CEF.
  setFact(@"load_ended", @(pumpUntil(fmax(5, 60 - (now() - gStart)), ^BOOL {
            return gLoadEnd;
          })));
  @autoreleasepool {
    setFact(@"subviews", @(view.subviews.count));
  }
  return gLoadEnd;
}

static void stopCef(void) {
  if (gBrowser) {
    CefRefPtr<CefCookieManager> cookies = CefCookieManager::GetGlobalManager(nullptr);
    if (cookies) {
      cookies->FlushStore(nullptr);
    }
    pump(1);
    gBrowser->GetHost()->CloseBrowser(true);
    setFact(@"closed", @(pumpUntil(10, ^BOOL {
              return gClosed;
            })));
    gBrowser = nullptr;
    gClient = nullptr;
    pump(0.5);
  }
  setFact(@"shutdown", @"started");
  CefShutdown();
  gPumpStopped = true;
  killTimer();
  setFact(@"shutdown", @"done");
  setFact(@"pump_work_calls", @(gWorkCalls));
  setFact(@"helpers_left_after_shutdown", @(endHelpers(5)));
}

static NSString* rendererWord(NSDictionary* report) {
  NSString* renderer = report[@"renderer"];
  if (!renderer || [renderer isEqualToString:@"none"]) {
    return report.count == 0 ? @"unknown" : @"none";
  }
  return [renderer stringByReplacingOccurrencesOfString:@" " withString:@"_"];
}

static NSNumber* difference(NSDictionary* before, NSDictionary* after, NSString* key) {
  NSNumber* first = before[key];
  NSNumber* last = after[key];
  if (!first || !last) {
    return nil;
  }
  return @(last.doubleValue - first.doubleValue);
}

// Frames and timer ticks per second of the page over the given time, by the page's own clock.
static NSDictionary* measurePhase(double seconds, NSWindow* window) {
  NSDictionary* before = pageReport();
  pump(seconds);
  NSDictionary* after = pageReport();
  NSMutableDictionary* facts = [NSMutableDictionary dictionary];
  facts[@"window_visible"] = @((window.occlusionState & NSWindowOcclusionStateVisible) != 0);
  facts[@"page_answered"] = @(after.count > 0);
  facts[@"visibility"] = after[@"visibility"] ? after[@"visibility"] : NSNull.null;
  NSNumber* milliseconds = difference(before, after, @"now");
  if (milliseconds && milliseconds.doubleValue > 0) {
    double span = milliseconds.doubleValue / 1000;
    facts[@"seconds"] = @(rounded(span));
    NSNumber* frames = difference(before, after, @"raf");
    NSNumber* ticks = difference(before, after, @"interval");
    if (frames) {
      facts[@"frames_per_s"] = @(rounded(frames.doubleValue / span));
    }
    if (ticks) {
      facts[@"ticks_per_s"] = @(rounded(ticks.doubleValue / span));
    }
  }
  return facts;
}

// The covering window of another process (round-c-video of plan 06-30, beside this program).
static NSDictionary* coveredPhase(NSString* kind, double seconds, NSWindow* window) {
  NSString* program =
      [[ownExecutable() stringByDeletingLastPathComponent] stringByAppendingPathComponent:@"round-c-video"];
  NSTask* cover = startTask(program, @[ @"cover", kind, [NSString stringWithFormat:@"%g", seconds + 20] ], nil);
  bool appeared = false;
  if (cover) {
    int pid = cover.processIdentifier;
    appeared = pumpUntil(10, ^BOOL {
      for (NSDictionary* other in onScreenWindows()) {
        if ([other[(__bridge NSString*)kCGWindowOwnerPID] intValue] == pid &&
            [other[(__bridge NSString*)kCGWindowLayer] intValue] == 0) {
          return YES;
        }
      }
      return NO;
    });
    pump(1);
  }
  NSMutableDictionary* facts = [measurePhase(seconds, window) mutableCopy];
  facts[@"cover_appeared"] = @(appeared);
  if (cover) {
    [cover terminate];
    if (!pumpUntil(5, ^BOOL {
          return !cover.running;
        })) {
      kill(cover.processIdentifier, SIGKILL);
    }
    [cover waitUntilExit];
  }
  return facts;
}

// ---- the checks ----

static void checkHost(NSString* side, NSString* page, NSString* cache, char* argv[]) {
  setWord(@"starts", @"no");
  setWord(@"protocol", @"unknown");
  setWord(@"gl", @"unknown");
  setWord(@"cookie", @"unknown");
  setWord(@"capture", @"unknown");
  setWord(@"screen", @"unknown");
  startWatcher();
  if (!startCef(side, page, cache, argv)) {
    reportDialogs(gDialogsBefore);
    return;
  }
  NSWindow* window = desktopWindow(NSMakeRect(100, 100, 640, 360));
  [window orderFrontRegardless];
  if (openPage(window)) {
    pump(3);
    NSDictionary* first = pageReport();
    NSDictionary* measured = measurePhase(5, window);
    setFact(@"uncovered", measured);
    NSDictionary* last = pageReport();
    setFact(@"page", last.count > 0 ? last : first);
    setWord(@"gl", rendererWord(last));
    NSString* cookie = last[@"cookieBefore"];
    if (cookie) {
      setWord(@"cookie", [cookie containsString:@"probe=1"] ? @"kept" : @"not-there");
    }
  }
  std::vector<pid_t> helpers = helperPids();
  recordHelpers(helpers);
  setFact(@"helpers", helperFacts(helpers));

  CGImageRef own = ownWindowImage(window.windowNumber);
  NSString* capture = pictureWord(own, @"own");
  NSDictionary* pageCounters = gFacts[@"page"];
  bool webgl = [pageCounters[@"context"] hasPrefix:@"webgl"];
  setWord(@"webgl_own", webgl ? webglWord(own, @"own") : @"no-context");
  NSString* form = gWords[@"form"];
  writePicture(own, [NSString stringWithFormat:@"cef-own-%@-%d.png", form, getpid()]);
  CGImageRelease(own);
  setWord(@"capture", capture);
  CGImageRef cut = screenImage([NSString stringWithFormat:@"cef-screen-%@-%d.png", form, getpid()], window);
  NSString* screen = pictureWord(cut, @"screen");
  setWord(@"webgl_screen", webgl ? webglWord(cut, @"screen") : @"no-context");
  CGImageRelease(cut);
  setWord(@"screen", screen);

  bool starts = gLoadEnd && [gFacts[@"load_end_seconds"] doubleValue] <= 60 &&
                ([capture isEqualToString:@"held"] || [screen isEqualToString:@"held"]);
  setWord(@"starts", starts ? @"yes" : @"no");
  if (gLoadEnd) {
    bool accepted = [gFacts[@"conforms"] boolValue];
    bool before = [gFacts[@"application_made"] isEqualToString:@"before the framework"];
    setWord(@"protocol", before ? (accepted ? @"yes" : @"no") : @"made-after");
  }
  stopCef();
  [window orderOut:nil];
  [window close];
  reportDialogs(gDialogsBefore);
}

static void checkCovered(NSString* side, NSString* page, NSString* cache, char* argv[]) {
  setWord(@"full_frames_per_s", @"unknown");
  setWord(@"full_ticks_per_s", @"unknown");
  setWord(@"uncovered_hidden_or_slow", @"unknown");
  startWatcher();
  if (!startCef(side, page, cache, argv)) {
    reportDialogs(gDialogsBefore);
    return;
  }
  NSScreen* screen = NSScreen.screens.firstObject;
  if (!screen) {
    setFact(@"error", @"no screen");
    return;
  }
  NSWindow* window = desktopWindow(screen.frame);
  [window orderFrontRegardless];
  if (openPage(window)) {
    pump(3);
    NSString* cookie = pageReport()[@"cookieBefore"];
    setFact(@"cookie_before", cookie);
    if (cookie) {
      setWord(@"cookie", [cookie containsString:@"probe=1"] ? @"kept" : @"not-there");
    }
    NSDictionary* uncovered = measurePhase(10, window);
    setFact(@"uncovered", uncovered);
    if (uncovered[@"frames_per_s"] && uncovered[@"visibility"] != NSNull.null) {
      bool hidden = [uncovered[@"visibility"] isEqual:@"hidden"] || [uncovered[@"frames_per_s"] doubleValue] < 5;
      setWord(@"uncovered_hidden_or_slow", @(hidden));
    }
    setFact(@"half", coveredPhase(@"half", 10, window));
    NSDictionary* full = coveredPhase(@"full", 30, window);
    setFact(@"full", full);
    if ([full[@"cover_appeared"] boolValue]) {
      setWord(@"full_frames_per_s", full[@"frames_per_s"]);
      setWord(@"full_ticks_per_s", full[@"ticks_per_s"]);
    }
    setFact(@"uncovered_again", measurePhase(5, window));
  }
  stopCef();
  [window orderOut:nil];
  [window close];
  reportDialogs(gDialogsBefore);
}

// The host that "end" kills: it loads the page, says so with a file and stays.
static void runStay(NSString* side, NSString* page, NSString* cache, char* argv[]) {
  startWatcher();
  if (!startCef(side, page, cache, argv)) {
    return;
  }
  NSWindow* window = desktopWindow(NSMakeRect(100, 100, 640, 360));
  [window orderFrontRegardless];
  if (openPage(window)) {
    [@"ready" writeToFile:@"cef-stay-ready" atomically:YES encoding:NSUTF8StringEncoding error:nil];
    pump(90);
  }
  stopCef();
}

static void checkEnd(NSString* side, NSString* page) {
  setWord(@"end", @"unknown");
  startWatcher();
  [NSFileManager.defaultManager removeItemAtPath:@"cef-stay-ready" error:nil];
  NSMutableDictionary* environment = [NSProcessInfo.processInfo.environment mutableCopy];
  [environment removeObjectForKey:@"ROUND_C_PARTIAL"];
  NSTask* host = startTask(ownExecutable(), @[ @"stay", side, page ], environment);
  if (!host) {
    return;
  }
  double limit = now() + 60;
  while (host.running && now() < limit && ![NSFileManager.defaultManager fileExistsAtPath:@"cef-stay-ready"]) {
    [NSThread sleepForTimeInterval:0.2];
  }
  bool ready = [NSFileManager.defaultManager fileExistsAtPath:@"cef-stay-ready"];
  setFact(@"host_ready", @(ready));
  [NSThread sleepForTimeInterval:3];
  std::vector<pid_t> helpers = helperPids();
  recordHelpers(helpers);
  setFact(@"helpers_before", helperFacts(helpers));
  if (!ready || !host.running || helpers.empty()) {
    kill(host.processIdentifier, SIGKILL);
    [host waitUntilExit];
    setFact(@"helpers_left", @(endHelpers(30)));
    reportDialogs(gDialogsBefore);
    return;
  }
  kill(host.processIdentifier, SIGKILL);
  double killed = now();
  [host waitUntilExit];
  std::vector<pid_t> left = helperPids();
  while (!left.empty() && now() - killed < 30) {
    [NSThread sleepForTimeInterval:0.1];
    left = helperPids();
  }
  if (left.empty()) {
    setWord(@"end", @(rounded(now() - killed)));
  } else {
    setWord(@"end", @"left");
    setFact(@"helpers_left", helperFacts(left));
    endHelpers(0);
  }
  reportDialogs(gDialogsBefore);
}

// One request of the media page: started by the program, or by a click for getDisplayMedia, which needs a gesture.
static NSDictionary* mediaRequest(NSString* name, NSString* script) {
  gAsking = name;
  if (script) {
    CefRefPtr<CefFrame> frame = gBrowser->GetMainFrame();
    frame->ExecuteJavaScript(script.UTF8String, frame->GetURL(), 0);
  } else {
    CefMouseEvent event;
    event.x = 50;
    event.y = 50;
    CefRefPtr<CefBrowserHost> host = gBrowser->GetHost();
    host->SendMouseClickEvent(event, MBT_LEFT, false, 1);
    host->SendMouseClickEvent(event, MBT_LEFT, true, 1);
  }
  NSString* word = nil;
  // The page gives up after 15 s; a moment more for its answer to arrive.
  double limit = now() + 17;
  while (now() < limit) {
    pump(0.5);
    id value = pageReport()[name];
    if ([value isKindOfClass:[NSString class]] && ![value isEqualToString:@"waiting"]) {
      word = value;
      break;
    }
  }
  NSDictionary* handler = gAsked[name];
  NSDictionary* result = @{
    @"bits" : handler ? handler[@"bits"] : @"not called",
    @"answer" : handler ? handler[@"answer"] : @"none",
    @"page" : word ? word : @"no answer",
  };
  setFact(name, result);
  return result;
}

static void checkMedia(NSString* side, NSString* page, NSString* cache, char* argv[]) {
  gPageText = kMediaPage;
  gAsked = [NSMutableDictionary dictionary];
  setFact(@"made_up_devices", @(gMadeUp));
  startWatcher();
  if (!startCef(side, page, cache, argv)) {
    reportDialogs(gDialogsBefore);
    return;
  }
  NSWindow* window = desktopWindow(NSMakeRect(100, 100, 640, 360));
  [window orderFrontRegardless];
  if (openPage(window)) {
    pump(1);
    NSDictionary* first = pageReport();
    setFact(@"page", first);
    mediaRequest(@"audio", @"askAudio()");
    mediaRequest(@"video", @"askVideo()");
    mediaRequest(@"desktop", @"askDesktop()");
    mediaRequest(@"display", nil);
    // A handler that was called for no request of its own stands here too.
    setFact(@"handler_calls", [gAsked copy]);
    setFact(@"page_at_end", pageReport());
  }
  stopCef();
  [window orderOut:nil];
  [window close];
  reportDialogs(gDialogsBefore);
}

static int runHelper(int argc, char* argv[]) {
  NSString* executable = ownExecutable();
  NSString* library = [[executable stringByDeletingLastPathComponent]
      stringByAppendingString:@"/../../../Chromium Embedded Framework.framework/Chromium Embedded Framework"];
  if (cef_load_library(library.fileSystemRepresentation) != 1) {
    fprintf(stderr, "helper: the framework did not load from %s\n", library.UTF8String);
    return 1;
  }
  fprintf(stderr, "helper started as %s, bundle %s\n", executable.UTF8String,
          NSBundle.mainBundle.bundlePath.UTF8String);
  CefMainArgs arguments(argc, argv);
  CefRefPtr<ProbeApp> app = new ProbeApp();
  return CefExecuteProcess(arguments, app, nullptr);
}

int main(int argc, char* argv[]) {
  @autoreleasepool {
    for (int i = 1; i < argc; i++) {
      if (strncmp(argv[i], "--type=", 7) == 0) {
        return runHelper(argc, argv);
      }
    }
    // The result goes to the real standard output; whatever CEF prints there goes to the notes.
    gResultFd = dup(1);
    dup2(2, 1);
    if (argc < 4) {
      note(@"usage: round-c-cef host|covered|end|stay|media <side bundle> <page> [made-up]");
      return 2;
    }
    NSString* mode = [NSString stringWithUTF8String:argv[1]];
    NSString* side = [NSString stringWithUTF8String:argv[2]];
    NSString* page = [NSString stringWithUTF8String:argv[3]];
    NSString* folder = [side stringByDeletingLastPathComponent];
    gFacts = [@{@"check" : mode, @"program" : @"round-c-cef"} mutableCopy];
    gWords = [NSMutableDictionary dictionary];
    gDialogs = [NSMutableSet set];
    gOwners = [NSMutableSet set];
    gNotices = [NSMutableSet set];
    gNoticesBefore = [NSSet set];
    gRecorded = [NSMutableSet set];
    gDialogsBefore = [NSSet set];
    gPidFile = [folder stringByAppendingPathComponent:@"cef-helpers.pids"];
    const char* partial = getenv("ROUND_C_PARTIAL");
    gPartial = partial ? [NSString stringWithUTF8String:partial] : nil;
    // Both host runs and the covered run share the profile, so that a later run finds the first one's cookie.
    NSString* cache = [folder stringByAppendingPathComponent:@"cef-cache"];

    if ([mode isEqualToString:@"host"]) {
      startWatchdog(115, true);
      checkHost(side, page, cache, argv);
    } else if ([mode isEqualToString:@"covered"]) {
      startWatchdog(160, false);
      checkCovered(side, page, cache, argv);
    } else if ([mode isEqualToString:@"end"]) {
      startWatchdog(100, false);
      // This process starts no CEF; it needs an application only to read the helpers' own.
      [NSApplication sharedApplication];
      checkEnd(side, page);
    } else if ([mode isEqualToString:@"media"]) {
      gMediaCheck = true;
      gMadeUp = argc > 4 && strcmp(argv[4], "made-up") == 0;
      startWatchdog(100, false);
      // A profile of its own, so that no run of another check has answered anything in it.
      checkMedia(side, page, [folder stringByAppendingPathComponent:@"cef-cache-media"], argv);
    } else if ([mode isEqualToString:@"stay"]) {
      startWatchdog(150, false);
      gPrinted = true;
      runStay(side, page, [folder stringByAppendingPathComponent:@"cef-cache-end"], argv);
      return 0;
    } else {
      note(@"unknown check");
      return 2;
    }
    emit(YES);
  }
  return 0;
}
