//! The macOS host: a WKWebView inside the surface's engine view, the handler of `sucrose-wallpaper://` and the
//! navigation delegate. Everything here runs on the main thread, the thread of the surface, and WebKit calls its
//! delegates there.
//!
//! A request WebKit stopped must never be called again: WebKit answers that with an Objective-C exception, which ends
//! the process. So the requests that still wait are listed on the main thread, and every call on one is made on the main
//! thread right after it was looked up in that list, in the same turn of the run loop. Files are read on a queue of
//! their own, one piece at a time: the next piece is read only once the one before it was handed to WebKit, so a long
//! video never waits in memory and other requests are answered between its pieces.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    mem,
    path::{Path, PathBuf},
    ptr,
    sync::{
        Arc, Once,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchRetained, DispatchTime, MainThreadBound};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, class, define_class, ffi, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, Bool, Imp, NSObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSResponder, NSView,
    NSWindow,
};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventType, CGMouseButton};
use objc2_foundation::{
    NSData, NSDictionary, NSError, NSHTTPURLResponse, NSInteger, NSPoint, NSProcessInfo, NSRect, NSString, NSURL,
    NSURLAuthenticationChallenge, NSURLAuthenticationMethodServerTrust, NSURLCredential, NSURLErrorDomain,
    NSURLErrorResourceUnavailable, NSURLProtectionSpace, NSURLRequest, NSURLSessionAuthChallengeDisposition, NSUUID,
    ns_string,
};
use objc2_security::SecTrust;
use objc2_web_kit::{
    WKAudiovisualMediaTypes, WKContentWorld, WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction,
    WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType,
    WKPermissionDecision, WKPreferences, WKSecurityOrigin, WKUIDelegate, WKURLSchemeHandler, WKURLSchemeTask,
    WKUserContentController, WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
    WKWebsiteDataStore, WKWindowFeatures,
};
use sucrose_engine_web::{
    origin::{self, Origin, WEBKIT_SCHEME},
    pages,
    serve::{self, Content, Reply},
};
use sucrose_platform::{
    DesktopSurface,
    input::{ClickCounter, HeldButtons, InputEvent, KeyModifiers, KeyStroke, MouseButton, StrokeKind},
    macos::{unwindowed, wheel_event},
};

use super::{
    CaptureSwitch, DocumentScripts, FailedHook, HostError, HostStart, LoadedHook, Page, PageCallsHook, Restarts,
    capture_switch, given_up, may_navigate,
};
use crate::store::{self, DataStore};

/// The most bytes of a file read and handed to WebKit at once.
const PIECE: u64 = 1024 * 1024;

/// How long after a page's content began to arrive the view is shown even though the load has not finished: a page
/// with a request that never ends must not stay black.
const SHOW_AFTER_COMMIT: Duration = Duration::from_secs(2);

/// The status of a load whose response says nothing else: what a page of the scheme that was served has, and a document
/// that was handed to the web view.
const SERVED: i32 = 200;

/// How often in a row the YouTube document is loaded again in place of a load of its address, without one that
/// finished in between.
const DOCUMENT_RELOADS: u8 = 3;

/// Settles in the second animation frame of the page: two frames after it was shown again, it has painted.
const TWO_FRAMES: &str =
    "await new Promise(function (done) { requestAnimationFrame(function () { requestAnimationFrame(done); }); });";

/// `WKDisplayCapturePermissionDecisionDeny` of `WKUIDelegatePrivate.h`.
const DENY_DISPLAY_CAPTURE: NSInteger = 0;

/// The numbers of the hosts and of the requests of this process.
static NEXT: AtomicU64 = AtomicU64::new(1);

/// A request WebKit still waits for.
struct Waiting {
    /// The host whose web view asked.
    host: u64,
    task: Retained<ProtocolObject<dyn WKURLSchemeTask>>,
}

thread_local! {
    /// The requests that may still be called, by their number. Only the main thread has entries.
    static WAITING: RefCell<HashMap<u64, Waiting>> = RefCell::default();
}

/// The task of the request `id`, while WebKit waits for it.
fn task_of(id: u64) -> Option<Retained<ProtocolObject<dyn WKURLSchemeTask>>> {
    WAITING.with_borrow(|waiting| waiting.get(&id).map(|request| request.task.clone()))
}

/// Takes the request `id` off the list.
fn forget(id: u64) {
    // Dropped after the borrow has ended: releasing a task may run code of WebKit.
    let gone = WAITING.with_borrow_mut(|waiting| waiting.remove(&id));
    drop(gone);
}

/// Takes every request that `gone` names off the list.
fn forget_if(gone: impl Fn(&Waiting) -> bool) {
    let taken: Vec<Waiting> = WAITING.with_borrow_mut(|waiting| {
        let ids: Vec<u64> = waiting
            .iter()
            .filter(|(_, request)| gone(request))
            .map(|(id, _)| *id)
            .collect();
        ids.iter().filter_map(|id| waiting.remove(id)).collect()
    });
    drop(taken);
}

/// Ends the request `id` as successful, when WebKit still waits for it.
fn finish(id: u64) {
    if let Some(task) = task_of(id) {
        // SAFETY: main thread; the task was on the list in this turn of the run loop, so WebKit has not stopped it,
        // it has its response and it was not ended before.
        unsafe { task.didFinish() };
    }
    forget(id);
}

/// Ends the request `id` as failed, when WebKit still waits for it.
fn fail(id: u64) {
    if let Some(task) = task_of(id) {
        // SAFETY: a constant of Foundation that is never written; no user info is given.
        let error =
            unsafe { NSError::errorWithDomain_code_userInfo(NSURLErrorDomain, NSURLErrorResourceUnavailable, None) };
        // SAFETY: main thread; the task was on the list in this turn of the run loop and was not ended before.
        unsafe { task.didFailWithError(&error) };
    }
    forget(id);
}

/// Hands bytes to the request `id`, when WebKit still waits for it.
fn give(id: u64, bytes: &[u8]) {
    if let Some(task) = task_of(id) {
        // SAFETY: main thread; the task was on the list in this turn of the run loop and has its response.
        unsafe { task.didReceiveData(&NSData::with_bytes(bytes)) };
    }
}

/// The part of a file that is still to be sent for one request. It moves between the reader queue, which reads, and the
/// main thread, which hands the piece to WebKit.
struct Body {
    id: u64,
    path: PathBuf,
    file: Option<File>,
    offset: u64,
    left: u64,
    queue: DispatchRetained<DispatchQueue>,
}

impl Body {
    /// Reads the next piece, on the reader queue, and takes it to the main thread.
    fn read(mut self) {
        let piece = self.piece();
        DispatchQueue::main().exec_async(move || self.deliver(piece));
    }

    fn piece(&mut self) -> io::Result<Vec<u8>> {
        let file = match &mut self.file {
            Some(file) => file,
            None => {
                let mut file = File::open(&self.path)?;
                file.seek(SeekFrom::Start(self.offset))?;
                self.file.insert(file)
            }
        };
        // At most PIECE, so the number fits every usize.
        let mut piece = vec![0; self.left.min(PIECE) as usize];
        // A file that shrank since it was planned fails here: its length was already promised.
        file.read_exact(&mut piece)?;
        Ok(piece)
    }

    /// Hands a piece to WebKit, on the main thread, and asks for the next one.
    fn deliver(mut self, piece: io::Result<Vec<u8>>) {
        autoreleasepool(|_| {
            // Stopped meanwhile: the file is closed with this value and nothing is called.
            if task_of(self.id).is_none() {
                return;
            }
            match piece {
                Ok(piece) => {
                    give(self.id, &piece);
                    self.left = self.left.saturating_sub(piece.len() as u64);
                    if self.left == 0 {
                        finish(self.id);
                    } else {
                        let queue = self.queue.clone();
                        queue.exec_async(move || self.read());
                    }
                }
                Err(error) => {
                    tracing::warn!(kind = ?error.kind(), "a served file cannot be read");
                    fail(self.id);
                }
            }
        });
    }
}

/// The response WebKit gets for a planned reply: its status, type, length and headers.
fn response(url: &NSURL, reply: &Reply) -> Option<Retained<NSHTTPURLResponse>> {
    let length = match &reply.content {
        Content::Text(text) => text.len() as u64,
        Content::File { len, .. } => *len,
    };
    let mut names = vec![NSString::from_str("Content-Type"), NSString::from_str("Content-Length")];
    let mut values = vec![NSString::from_str(reply.mime), NSString::from_str(&length.to_string())];
    for (name, value) in &reply.headers {
        names.push(NSString::from_str(name));
        values.push(NSString::from_str(value));
    }
    let names: Vec<&NSString> = names.iter().map(|name| &**name).collect();
    let values: Vec<&NSString> = values.iter().map(|value| &**value).collect();
    NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
        NSHTTPURLResponse::alloc(),
        url,
        reply.status as NSInteger,
        Some(ns_string!("HTTP/1.1")),
        Some(&NSDictionary::from_slices(&names, &values)),
    )
}

/// What the delegate of one host holds. It holds no web view, which holds it.
struct Ivars {
    host: u64,
    roots: Vec<PathBuf>,
    /// The queue the files of this host are read on.
    reader: DispatchRetained<DispatchQueue>,
    /// The status of the main frame's last response.
    status: Cell<i32>,
    /// A main-frame load ended and the engine heard of it, so a page or a failed one is shown.
    shown: Cell<bool>,
    /// What the web view shows.
    page: Page,
    /// The YouTube document was just handed to the web view, so the next load of its address is that one.
    own_load: Cell<bool>,
    /// The loads of the document's address replaced by the document since the last finished load.
    reloads: Cell<u8>,
    page_calls: PageCallsHook,
    on_loaded: LoadedHook,
    allow_invalid_certificates: bool,
    /// How often the web content process of this page was started again.
    restarts: RefCell<Restarts>,
    on_failed: FailedHook,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SucroseWebViewDelegate"]
    #[ivars = Ivars]
    struct Delegate;

    // SAFETY: NSObject implements the protocol.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the two methods have the signatures the protocol declares.
    unsafe impl WKURLSchemeHandler for Delegate {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start_task(&self, _web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            autoreleasepool(|_| self.answer(task));
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop_task(&self, _web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            forget_if(|request| ptr::eq(Retained::as_ptr(&request.task), task));
        }
    }

    // SAFETY: every method has the signature the protocol declares, and each decision handler is called once.
    unsafe impl WKNavigationDelegate for Delegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn action_policy(
            &self,
            web_view: &WKWebView,
            action: &WKNavigationAction,
            decide: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            autoreleasepool(|_| {
                if refused(action) {
                    decide.call((WKNavigationActionPolicy::Cancel,));
                    return;
                }
                if !self.would_ask_the_network(action) {
                    decide.call((WKNavigationActionPolicy::Allow,));
                    return;
                }
                decide.call((WKNavigationActionPolicy::Cancel,));
                let reloads = &self.ivars().reloads;
                if reloads.get() >= DOCUMENT_RELOADS {
                    tracing::warn!("the YouTube page asks to be loaded again and again, it stays as it is");
                } else {
                    reloads.set(reloads.get() + 1);
                    if let Err(error) = self.load(web_view) {
                        tracing::warn!(%error, "the YouTube page cannot be loaded again");
                    }
                }
            });
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn response_policy(
            &self,
            _web_view: &WKWebView,
            response: &WKNavigationResponse,
            decide: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // SAFETY: main thread; the calls only read the response WebKit passed in.
            let (main_frame, shown, answer) = unsafe {
                (
                    response.isForMainFrame(),
                    response.canShowMIMEType(),
                    response.response(),
                )
            };
            if main_frame {
                // A response that is not of HTTP has no status.
                let status = answer
                    .downcast::<NSHTTPURLResponse>()
                    .map_or(SERVED, |http| i32::try_from(http.statusCode()).unwrap_or(0));
                self.ivars().status.set(status);
            }
            // What WebKit does without this method: a type it cannot show is not loaded.
            decide.call((if shown {
                WKNavigationResponsePolicy::Allow
            } else {
                WKNavigationResponsePolicy::Cancel
            },));
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn committed(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            tracing::debug!("page content arrives");
            show_later(web_view, self.mtm());
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.ivars().reloads.set(0);
            // The next load starts from the status of a served page again.
            autoreleasepool(|_| self.loaded(web_view, self.ivars().status.replace(SERVED)));
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn failed(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            autoreleasepool(|_| self.load_failed(web_view, error));
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed_early(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            autoreleasepool(|_| self.load_failed(web_view, error));
        }

        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn challenge(
            &self,
            _web_view: &WKWebView,
            challenge: &NSURLAuthenticationChallenge,
            answer: &DynBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
        ) {
            autoreleasepool(|_| match self.accepted_trust(challenge) {
                Some(credential) => answer.call((
                    NSURLSessionAuthChallengeDisposition::UseCredential,
                    Retained::as_ptr(&credential).cast_mut(),
                )),
                None => answer.call((
                    NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                    ptr::null_mut(),
                )),
            });
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn content_process_ended(&self, web_view: &WKWebView) {
            autoreleasepool(|_| self.restart(web_view));
        }
    }

    // SAFETY: every method has the signature the protocol declares, and each completion handler is called once, before
    // the method returns: nothing a page asks for waits for a person.
    unsafe impl WKUIDelegate for Delegate {
        /// No new window and no new tab.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            _web_view: &WKWebView,
            _configuration: &WKWebViewConfiguration,
            _action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            tracing::debug!("a new window of the page is refused");
            None
        }

        #[unsafe(method(webViewDidClose:))]
        fn closed(&self, _web_view: &WKWebView) {
            tracing::debug!("the page asked to be closed, the wallpaper stays");
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(&self, _web_view: &WKWebView, _message: &NSString, _frame: &WKFrameInfo, done: &DynBlock<dyn Fn()>) {
            done.call(());
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            _web_view: &WKWebView,
            _message: &NSString,
            _frame: &WKFrameInfo,
            done: &DynBlock<dyn Fn(Bool)>,
        ) {
            done.call((Bool::NO,));
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            _web_view: &WKWebView,
            _prompt: &NSString,
            _default_text: Option<&NSString>,
            _frame: &WKFrameInfo,
            done: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            done.call((ptr::null_mut(),));
        }

        /// The camera and the microphone (06-CONTEXT D-65 (1)): every page may have them. WebKit has checked the page's
        /// own rule for the frame and asked macOS before it calls.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn media_capture(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            kind: WKMediaCaptureType,
            decide: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            tracing::info!(kind = kind.0, "a page gets the camera or the microphone");
            decide.call((WKPermissionDecision::Grant,));
        }

        #[unsafe(method(webView:requestDeviceOrientationAndMotionPermissionForOrigin:initiatedByFrame:decisionHandler:))]
        fn motion(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            decide: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            tracing::debug!("a page asked for the motion of the device, refused");
            decide.call((WKPermissionDecision::Deny,));
        }
    }

    // A method of no protocol the bindings know: WebKit looks for it by its name (`WKUIDelegatePrivate.h`).
    impl Delegate {
        /// The picture and the sound of the screen (06-CONTEXT D-61): refused. Without this method WebKit shows its own
        /// choice of a screen.
        // SAFETY: the signature is the one WebKit declares (a BOOL, then a block that takes an NSInteger), and the
        // decision handler is called once.
        #[unsafe(method(_webView:requestDisplayCapturePermissionForOrigin:initiatedByFrame:withSystemAudio:decisionHandler:))]
        fn display_capture(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _system_audio: Bool,
            decide: &DynBlock<dyn Fn(NSInteger)>,
        ) {
            tracing::debug!("a page asked for the picture of the screen, refused");
            decide.call((DENY_DISPLAY_CAPTURE,));
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: -[NSObject init] takes no arguments and returns the initialised object.
        unsafe { msg_send![super(this), init] }
    }

    /// Loads the page of the wallpaper from its start: the address, or the YouTube document as the answer to its own.
    fn load(&self, web_view: &WKWebView) -> Result<(), HostError> {
        match &self.ivars().page {
            Page::Address(address) => {
                let url = url_of(address)?;
                let request = NSURLRequest::requestWithURL(&url);
                // SAFETY: main thread; WebKit copies the request.
                unsafe { web_view.loadRequest(&request) };
            }
            Page::YouTube(document) => {
                let url = url_of(document.url())?;
                let request = NSURLRequest::requestWithURL(&url);
                self.ivars().own_load.set(true);
                // SAFETY: main thread; WebKit copies the request and the text. The request is not sent.
                unsafe {
                    web_view.loadSimulatedRequest_responseHTMLString(&request, &NSString::from_str(document.html()));
                }
            }
        }
        Ok(())
    }

    /// The credential for the trust of a server, only with Allow invalid certificates (D-037); `None` leaves every
    /// challenge to macOS, which rejects an invalid certificate.
    fn accepted_trust(&self, challenge: &NSURLAuthenticationChallenge) -> Option<Retained<NSURLCredential>> {
        if !self.ivars().allow_invalid_certificates {
            return None;
        }
        let space = protection_space(challenge)?;
        // SAFETY: a constant of Foundation that is never written.
        let server_trust_method = unsafe { NSURLAuthenticationMethodServerTrust };
        if !space.authenticationMethod().isEqualToString(server_trust_method) {
            return None;
        }
        let trust = server_trust(&space);
        if trust.is_null() {
            return None;
        }
        // SAFETY: +[NSURLCredential credentialForTrust:] takes the SecTrustRef read above, which the protection space
        // keeps alive here, and returns a new autoreleased credential that retains it.
        Some(unsafe { msg_send![class!(NSURLCredential), credentialForTrust: trust] })
    }

    /// The web content process of the page ended: the page is loaded again, at most 3 times in 60 s. After that the
    /// wallpaper cannot be shown.
    fn restart(&self, web_view: &WKWebView) {
        // WebKit stops the requests of an ended process; none of them may be called again either way.
        let host = self.ivars().host;
        forget_if(|request| request.host == host);
        if !self.ivars().restarts.borrow_mut().allow(Instant::now()) {
            (self.ivars().on_failed)("the web content process of the page ended again and again");
            return;
        }
        tracing::warn!("the web content process of the page ended, the page is loaded again");
        if let Err(error) = self.load(web_view) {
            tracing::warn!(%error, "the page cannot be loaded again");
            (self.ivars().on_failed)("the page cannot be loaded again after its web content process ended");
        }
    }

    /// Whether `action` would fetch the address of the YouTube document from the network: a reload of the page (its own
    /// script after a player error, or WebKit's after its content process ended). The document is loaded again instead,
    /// because nothing of Sucrose answers at that address.
    fn would_ask_the_network(&self, action: &WKNavigationAction) -> bool {
        let ivars = self.ivars();
        if !matches!(ivars.page, Page::YouTube(_)) {
            return false;
        }
        // SAFETY: main thread; the calls only read the action WebKit passed in.
        let (frame, request, kind) = unsafe { (action.targetFrame(), action.request(), action.navigationType()) };
        // SAFETY: main thread; a plain getter of the frame.
        if !frame.is_some_and(|frame| unsafe { frame.isMainFrame() }) {
            return false;
        }
        let ours = request
            .URL()
            .and_then(|url| url.absoluteString())
            .is_some_and(|url| origin::url_path(&url.to_string()).is_some());
        ours && !(kind == WKNavigationType::Other && ivars.own_load.replace(false))
    }

    /// Answers one request of the scheme with what the shared planner decides.
    fn answer(&self, task: &ProtocolObject<dyn WKURLSchemeTask>) {
        let ivars = self.ivars();
        // SAFETY: main thread; the task is the one WebKit just handed over.
        let request = unsafe { task.request() };
        let head = request
            .HTTPMethod()
            .is_some_and(|method| method.to_string().eq_ignore_ascii_case("HEAD"));
        let range = request
            .valueForHTTPHeaderField(ns_string!("Range"))
            .map(|value| value.to_string());

        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let waiting = Waiting {
            host: ivars.host,
            task: task.retain(),
        };
        WAITING.with_borrow_mut(|list| list.insert(id, waiting));
        let Some(url) = request.URL() else {
            fail(id);
            return;
        };
        let address = url.absoluteString().map(|text| text.to_string()).unwrap_or_default();
        let roots: Vec<&Path> = ivars.roots.iter().map(PathBuf::as_path).collect();
        let reply = serve::plan_on(Origin::WebKit, &address, range.as_deref(), &roots);
        let Some(response) = response(&url, &reply) else {
            tracing::warn!(status = reply.status, "a response cannot be made");
            fail(id);
            return;
        };
        let Some(task) = task_of(id) else {
            return;
        };
        // SAFETY: main thread; the task was on the list in this turn of the run loop and has no response yet.
        unsafe { task.didReceiveResponse(&response) };
        match reply.content {
            _ if head => finish(id),
            Content::Text(text) => {
                if !text.is_empty() {
                    give(id, text.as_bytes());
                }
                finish(id);
            }
            Content::File { len: 0, .. } => finish(id),
            Content::File { path, start, len } => {
                let body = Body {
                    id,
                    path,
                    file: None,
                    offset: start,
                    left: len,
                    queue: ivars.reader.clone(),
                };
                ivars.reader.exec_async(move || body.read());
            }
        }
    }

    /// A main-frame load ended: the page gets its calls, the engine hears of it and the view is shown.
    fn loaded(&self, web_view: &WKWebView, status: i32) {
        let ivars = self.ivars();
        // SAFETY: main thread; the web view is the one WebKit passed in.
        let url = unsafe { web_view.URL() }
            .and_then(|url| url.absoluteString())
            .map(|text| text.to_string())
            .unwrap_or_default();
        tracing::info!(url = ?url, status, "page loaded");
        for call in (ivars.page_calls)(&url, status) {
            tracing::debug!(kind = call.kind, key = ?call.key, "page call");
            run_script(web_view, &call.script);
        }
        ivars.shown.set(true);
        (ivars.on_loaded)(&url, status);
        show(web_view);
    }

    /// A main-frame load failed: logged by its code only (no address and no path), and reported with status 0.
    fn load_failed(&self, web_view: &WKWebView, error: &NSError) {
        let ivars = self.ivars();
        let domain = error.domain().to_string();
        let code = error.code();
        if given_up(&domain, code, ivars.shown.get()) {
            tracing::debug!(domain = %domain, code, "a load was given up");
            return;
        }
        tracing::warn!(domain = %domain, code, "page load failed");
        ivars.status.set(SERVED);
        ivars.shown.set(true);
        (ivars.on_loaded)("", 0);
        show(web_view);
    }
}

/// The protection space of `challenge`. What WebKit hands its delegate is a stand-in, an `NSProxy` that has no method of a
/// challenge itself and forwards every message to a real one. `msg_send!`, and with it Foundation's binding, looks the
/// method up in the class first in a debug build and panics when it is not there, so this message is sent as Objective-C
/// code sends it. The space that comes back is a real object, whose methods the bindings find.
fn protection_space(challenge: &NSURLAuthenticationChallenge) -> Option<Retained<NSURLProtectionSpace>> {
    type Getter = unsafe extern "C-unwind" fn(*const NSURLAuthenticationChallenge, Sel) -> *mut NSURLProtectionSpace;
    // SAFETY: objc_msgSend is called with the type of the method it runs: -[NSURLAuthenticationChallenge protectionSpace]
    // takes nothing beside the receiver and the selector and returns an object, on arm64 and on x86_64 alike.
    let send = unsafe { mem::transmute::<Imp, Getter>(ffi::objc_msgSend) };
    // SAFETY: the receiver lives for the length of the call and answers this message, itself or by forwarding it.
    let space = unsafe { send(challenge, sel!(protectionSpace)) };
    // SAFETY: null, or an object the call returned without giving it away, which nothing has released yet.
    unsafe { Retained::retain(space) }
}

/// The trust of the server `space` holds, or null. Foundation's binding leaves the getter out because it names a type of
/// the Security framework. The space owns what is returned.
fn server_trust(space: &NSURLProtectionSpace) -> *const SecTrust {
    // SAFETY: -[NSURLProtectionSpace serverTrust] takes no argument and returns the SecTrustRef it holds or null.
    unsafe { msg_send![space, serverTrust] }
}

/// Whether a navigation is refused outright: a download, or an address another program would open.
fn refused(action: &WKNavigationAction) -> bool {
    // SAFETY: main thread; the calls only read the action WebKit passed in.
    let (download, request) = unsafe { (action.shouldPerformDownload(), action.request()) };
    if download {
        tracing::debug!("a download of the page is refused");
        return true;
    }
    let scheme = request
        .URL()
        .and_then(|url| url.scheme())
        .map(|scheme| scheme.to_string());
    if scheme.is_some_and(|scheme| !may_navigate(&scheme)) {
        tracing::debug!("a navigation to another program is refused");
        return true;
    }
    false
}

/// The data store of `store`.
fn data_store(store: DataStore, mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore> {
    // SAFETY: main thread; the call takes no argument. It comes before any other class method of WKWebsiteDataStore: a
    // program without a bundle crashed at one in a process that had made no store object yet (06-PROBE.md, stores).
    let nothing = unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) };
    let DataStore::Persistent(id) = store else {
        return nothing;
    };
    let Some(uuid) = NSUUID::from_string(&NSString::from_str(&store::text(&id))) else {
        tracing::warn!("the identifier of the web data store is refused, the page keeps nothing this run");
        return nothing;
    };
    // SAFETY: main thread; the identifier is a valid NSUUID and none of the two WebKit raises an exception for, because
    // `store::identifier` gives neither out.
    unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&uuid, mtm) }
}

/// A new random identifier for a data store; all zeros, which nothing accepts, when it cannot be read.
#[must_use]
pub fn new_identifier() -> [u8; 16] {
    autoreleasepool(|_| store::parse(&NSUUID::UUID().UUIDString().to_string()).unwrap_or_default())
}

/// The URL of an address.
fn url_of(address: &str) -> Result<Retained<NSURL>, HostError> {
    NSURL::URLWithString(&NSString::from_str(address)).ok_or(HostError::Address)
}

/// Shows the view, which is transparent over the black surface until its page has something to show.
fn show(web_view: &WKWebView) {
    web_view.setAlphaValue(1.0);
}

/// [`show`] after [`SHOW_AFTER_COMMIT`].
fn show_later(web_view: &WKWebView, mtm: MainThreadMarker) {
    let view = MainThreadBound::new(web_view.retain(), mtm);
    let scheduled = DispatchTime::try_from(SHOW_AFTER_COMMIT).is_ok_and(|when| {
        DispatchQueue::main()
            .after(when, move || {
                if let Some(mtm) = MainThreadMarker::new() {
                    autoreleasepool(|_| show(view.get(mtm)));
                }
            })
            .is_ok()
    });
    if !scheduled {
        show(web_view);
    }
}

/// Runs a script in the main frame; an error of it is logged at debug, the script never.
fn run_script(web_view: &WKWebView, script: &str) {
    let done = RcBlock::new(|_value: *mut AnyObject, error: *mut NSError| {
        // SAFETY: WebKit passes null or an error that lives for the length of the call.
        if let Some(error) = unsafe { error.as_ref() } {
            tracing::debug!(
                domain = %error.domain(),
                code = error.code(),
                error = %error.localizedDescription(),
                "a page script failed"
            );
        }
    });
    // SAFETY: main thread; the string is copied by WebKit and the block is copied until it was called.
    unsafe { web_view.evaluateJavaScript_completionHandler(&NSString::from_str(script), Some(&done)) };
}

/// The view behind a surface's native handle, retained for as long as the result lives.
fn view_at(handle: u64) -> Option<Retained<NSView>> {
    MainThreadMarker::new()?;
    let pointer = ptr::with_exposed_provenance_mut::<NSView>(usize::try_from(handle).ok()?);
    // SAFETY: main thread (checked above). The handle is the one of a live DesktopSurface, the exposed address of the
    // view it owns, and the renderer drops the engine before the surface; null is answered with None.
    unsafe { Retained::retain(pointer) }
}

/// Closes the screen for every document of a view that is made with `preferences` (06-CONTEXT D-65 (2)): with the
/// screen capture switch where WebKit has it, else with the switch of all media devices, which takes the microphone and
/// the camera from the view's pages too. Both are private, so each is looked up before it is used.
fn close_the_screen(preferences: &WKPreferences) {
    let has_screen = preferences.respondsToSelector(sel!(_setScreenCaptureEnabled:));
    let has_devices = preferences.respondsToSelector(sel!(_setMediaDevicesEnabled:));
    match capture_switch(has_screen, has_devices) {
        CaptureSwitch::Screen => {
            // SAFETY: main thread; the preferences answer this message, looked up right above. It takes one BOOL and
            // returns nothing.
            let () = unsafe { msg_send![preferences, _setScreenCaptureEnabled: Bool::NO] };
        }
        CaptureSwitch::Devices => {
            // SAFETY: main thread; the preferences answer this message, looked up right above. It takes one BOOL and
            // returns nothing.
            let () = unsafe { msg_send![preferences, _setMediaDevicesEnabled: Bool::NO] };
            static SAID: Once = Once::new();
            SAID.call_once(|| {
                tracing::warn!(
                    "this WebKit has no switch against the screen capture alone, its pages get no microphone and no \
                     camera either"
                );
            });
        }
        CaptureSwitch::Missing => {
            static SAID: Once = Once::new();
            SAID.call_once(|| {
                tracing::warn!(
                    "this WebKit has no switch against the screen capture, only Sucrose's delegate and page script hold \
                     it back"
                );
            });
        }
    }
}

/// A script that runs in every frame of every new document, before the page's own scripts.
fn add_script(controller: &WKUserContentController, script: &str, mtm: MainThreadMarker) {
    // SAFETY: main thread; the string is copied, and the controller retains the script.
    unsafe {
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
            WKUserScript::alloc(mtm),
            &NSString::from_str(script),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
        );
        controller.addUserScript(&script);
    }
}

define_class!(
    // SAFETY: WKWebView may be subclassed; the class adds no state, answers one method of NSView and does not implement
    // Drop.
    #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SucrosePageView"]
    struct PageView;

    impl PageView {
        /// No menu of WebKit: the page has its `contextmenu` event, and the menu of a right click on the desktop is the
        /// Finder's (06-CONTEXT D-65 (9)). AppKit shows no menu without items.
        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, _event: &NSEvent) {
            autoreleasepool(|_| menu.removeAllItems());
        }
    }
);

impl PageView {
    fn new(mtm: MainThreadMarker, frame: NSRect, configuration: &WKWebViewConfiguration) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: main thread; the designated initialiser of WKWebView with its types.
        unsafe { msg_send![super(this), initWithFrame: frame, configuration: configuration] }
    }
}

/// What a button of the mouse does.
#[derive(Debug, Clone, Copy)]
enum Stroke {
    Press,
    Drag,
    Release,
}

/// What the page was told of the mouse.
struct Mouse {
    /// The buttons the page holds. Nothing asks macOS for the buttons of the moment, which can be past the event in hand.
    held: Cell<HeldButtons>,
    clicks: Cell<ClickCounter>,
    /// The click count of each button's latest press (left, right, middle), which its drag and release repeat.
    counts: Cell<[u8; 3]>,
    /// The clock of the click count.
    since: Instant,
}

impl Mouse {
    fn new() -> Self {
        Self {
            held: Cell::default(),
            clicks: Cell::default(),
            counts: Cell::default(),
            since: Instant::now(),
        }
    }

    /// Gives the web view one event at `place`, a point of its window, whose number is `window`. Keys and the focus click
    /// are not passed on yet.
    fn send(&self, view: &PageView, window: NSInteger, place: NSPoint, event: &InputEvent) {
        let mut held = self.held.get();
        match *event {
            InputEvent::MouseMove { .. } => {
                let buttons = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];
                match buttons.into_iter().zip(held.held()).find(|&(_, down)| down) {
                    Some((button, _)) => {
                        let clicks = self.counts.get()[button as usize];
                        give_button(view, (button, Stroke::Drag), window, place, clicks);
                    }
                    None => hover(view, window, place),
                }
            }
            InputEvent::Button { button, down: true, .. } => {
                held.press(button);
                let mut clicks = self.clicks.get();
                let count = clicks.press(
                    button,
                    (place.x.round() as i32, place.y.round() as i32),
                    self.since.elapsed().as_secs_f64(),
                    sucrose_platform::macos::double_click_interval(),
                );
                self.clicks.set(clicks);
                let mut counts = self.counts.get();
                counts[button as usize] = count;
                self.counts.set(counts);
                give_button(view, (button, Stroke::Press), window, place, count);
            }
            InputEvent::Button {
                button, down: false, ..
            } => {
                // A release of a button the page does not hold is dropped.
                if held.release(button) {
                    let clicks = self.counts.get()[button as usize];
                    give_button(view, (button, Stroke::Release), window, place, clicks);
                }
            }
            InputEvent::Wheel { delta, .. } => wheel(view, place, delta),
            // A key of Windows never comes here, and the others were handed on before.
            InputEvent::Key { .. } | InputEvent::FocusClick | InputEvent::KeyStroke(_) => {}
        }
        self.held.set(held);
    }
}

/// Makes `web_view` the first responder of `window`, unless it or a view inside it is that already. WebKit then takes
/// its page for focused (the window says it is the key window, `DesktopSurface::count_as_key`).
fn focus(window: &NSWindow, web_view: &NSView) {
    let held = window
        .firstResponder()
        .and_then(|first| first.downcast::<NSView>().ok())
        .is_some_and(|first| first.isDescendantOf(web_view));
    if !held && !window.makeFirstResponder(Some(web_view)) {
        tracing::debug!("the web view does not take the keyboard focus");
    }
}

/// Gives the page one key of macOS in the window of number `window`: WebKit reads `key`, `code` and `keyCode` from the
/// NSEvent itself. A held key comes as repeated presses, none of them marked as a repeat, as a page gets it from CEF and
/// on Windows. Nothing of the key is logged (T-06-143).
fn give_key(web_view: &NSView, window: NSInteger, stroke: &KeyStroke) {
    let kind = match stroke.kind {
        StrokeKind::Down => NSEventType::KeyDown,
        StrokeKind::Up => NSEventType::KeyUp,
        StrokeKind::Modifier { .. } => NSEventType::FlagsChanged,
    };
    let text = |unit: u16| match unit {
        0 => NSString::new(),
        unit => NSString::from_str(&String::from_utf16_lossy(&[unit])),
    };
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::new(0.0, 0.0),
        key_flags(stroke.modifiers),
        NSProcessInfo::processInfo().systemUptime(),
        window,
        None,
        &text(stroke.character),
        &text(stroke.unmodified),
        false,
        stroke.code,
    );
    let Some(event) = event else {
        tracing::debug!("macOS made no key event, an input event is dropped");
        return;
    };
    match stroke.kind {
        StrokeKind::Down => web_view.keyDown(&event),
        StrokeKind::Up => web_view.keyUp(&event),
        StrokeKind::Modifier { .. } => web_view.flagsChanged(&event),
    }
}

/// The flags of an NSEvent that say which modifiers are held.
fn key_flags(held: KeyModifiers) -> NSEventModifierFlags {
    let mut flags = NSEventModifierFlags::empty();
    for (down, flag) in [
        (held.shift, NSEventModifierFlags::Shift),
        (held.control, NSEventModifierFlags::Control),
        (held.option, NSEventModifierFlags::Option),
        (held.command, NSEventModifierFlags::Command),
        (held.caps_lock, NSEventModifierFlags::CapsLock),
        (held.numeric_pad, NSEventModifierFlags::NumericPad),
        (held.function, NSEventModifierFlags::Function),
    ] {
        flags.set(flag, down);
    }
    flags
}

/// An event of the mouse for the window of number `window`, at `place` of that window.
fn mouse_event(
    kind: NSEventType,
    window: NSInteger,
    place: NSPoint,
    clicks: u8,
    pressure: f32,
) -> Option<Retained<NSEvent>> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        place,
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window,
        None,
        0,
        NSInteger::from(clicks),
        pressure,
    )
}

/// An event of the middle button. NSEvent's own constructor cannot say which of the other buttons it is, which a newer
/// WebKit asks (`buttonNumber`), so this one is made as a CoreGraphics event.
fn middle_event(kind: CGEventType, place: NSPoint, clicks: u8, pressure: f64) -> Option<Retained<NSEvent>> {
    let event = CGEvent::new_mouse_event(None, kind, unwindowed(place), CGMouseButton::Center)?;
    CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, i64::from(clicks));
    CGEvent::set_double_value_field(Some(&event), CGEventField::MouseEventPressure, pressure);
    NSEvent::eventWithCGEvent(&event)
}

/// Presses, drags or releases a button in the web view. These methods of WKWebView reach the page in a window that is not
/// the key window too.
fn give_button(view: &PageView, what: (MouseButton, Stroke), window: NSInteger, place: NSPoint, clicks: u8) {
    use MouseButton::{Left, Middle, Right};
    use Stroke::{Drag, Press, Release};

    let pressure: u8 = match what.1 {
        Press | Drag => 1,
        Release => 0,
    };
    let made = |kind| mouse_event(kind, window, place, clicks, f32::from(pressure));
    let other = |kind| middle_event(kind, place, clicks, f64::from(pressure));
    let event = match what {
        (Left, Press) => made(NSEventType::LeftMouseDown),
        (Left, Drag) => made(NSEventType::LeftMouseDragged),
        (Left, Release) => made(NSEventType::LeftMouseUp),
        (Right, Press) => made(NSEventType::RightMouseDown),
        (Right, Drag) => made(NSEventType::RightMouseDragged),
        (Right, Release) => made(NSEventType::RightMouseUp),
        (Middle, Press) => other(CGEventType::OtherMouseDown),
        (Middle, Drag) => other(CGEventType::OtherMouseDragged),
        (Middle, Release) => other(CGEventType::OtherMouseUp),
    };
    let Some(event) = event else {
        tracing::debug!("macOS made no mouse event, an input event is dropped");
        return;
    };
    match what {
        (Left, Press) => view.mouseDown(&event),
        (Left, Drag) => view.mouseDragged(&event),
        (Left, Release) => view.mouseUp(&event),
        (Right, Press) => view.rightMouseDown(&event),
        (Right, Drag) => view.rightMouseDragged(&event),
        (Right, Release) => view.rightMouseUp(&event),
        (Middle, Press) => view.otherMouseDown(&event),
        (Middle, Drag) => view.otherMouseDragged(&event),
        (Middle, Release) => view.otherMouseUp(&event),
    }
}

/// A move without a button. WKWebView hears such moves through a tracking area of its own, which a window that lets the
/// mouse through gets none of, and its public `mouseMoved:` does not reach the page. `_simulateMouseMove:` does (macOS
/// 13.0 and later); it is private, so it is looked up before it is sent.
fn hover(view: &PageView, window: NSInteger, place: NSPoint) {
    let Some(event) = mouse_event(NSEventType::MouseMoved, window, place, 0, 0.0) else {
        tracing::debug!("macOS made no mouse event, an input event is dropped");
        return;
    };
    if view.respondsToSelector(sel!(_simulateMouseMove:)) {
        // SAFETY: main thread; the web view answers this message, looked up right above. It takes one NSEvent, which
        // lives for the length of the call, and returns nothing.
        let () = unsafe { msg_send![view, _simulateMouseMove: &*event] };
    } else {
        static SAID: Once = Once::new();
        SAID.call_once(|| {
            tracing::info!("this WebKit takes no move without a button, a page does not feel the mouse hover");
        });
        view.mouseMoved(&event);
    }
}

/// Turns the wheel by `delta` whole pixels, positive away from the user.
fn wheel(view: &PageView, place: NSPoint, delta: i32) {
    let Some(event) = wheel_event(place, delta) else {
        tracing::debug!("macOS made no wheel event, an input event is dropped");
        return;
    };
    view.scrollWheel(&event);
}

/// The web view of one wallpaper, a child of the surface's engine view that follows its size.
pub struct Host {
    id: u64,
    web_view: Retained<PageView>,
    /// What the page was told of the mouse.
    mouse: Mouse,
    /// The navigation and UI delegate, which the web view holds weakly.
    delegate: Retained<Delegate>,
    /// What is registered to run in every new document.
    scripts: RefCell<DocumentScripts>,
}

impl Host {
    /// Puts a web view into the view `wid` names, as large as that view, and loads the page.
    ///
    /// # Errors
    /// [`HostError::NotMainThread`], [`HostError::NoView`] and [`HostError::Address`].
    pub fn start(wid: u64, start: &HostStart) -> Result<Self, HostError> {
        let mtm = MainThreadMarker::new().ok_or(HostError::NotMainThread)?;
        autoreleasepool(|_| {
            let parent = view_at(wid).ok_or(HostError::NoView)?;
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let delegate = Delegate::new(
                mtm,
                Ivars {
                    host: id,
                    roots: start.roots.clone(),
                    reader: DispatchQueue::new("sucrose.webkit.reader", None),
                    status: Cell::new(SERVED),
                    shown: Cell::new(false),
                    page: start.page.clone(),
                    own_load: Cell::new(false),
                    reloads: Cell::new(0),
                    page_calls: start.page_calls.clone(),
                    on_loaded: start.on_loaded.clone(),
                    allow_invalid_certificates: start.allow_invalid_certificates,
                    restarts: RefCell::default(),
                    on_failed: start.on_failed.clone(),
                },
            );
            let scripts = DocumentScripts::new(
                start.document_start_script.clone(),
                start.page_volume_shim.clone(),
                start.player_frame_script.clone(),
            );
            // SAFETY: main thread; every object is new or a part of the new configuration, the values are plain, and
            // the handler and the delegate are kept by the configuration and by the host.
            let web_view = unsafe {
                let configuration = WKWebViewConfiguration::new(mtm);
                configuration.setWebsiteDataStore(&data_store(start.data_store, mtm));
                configuration.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::None);
                configuration.setURLSchemeHandler_forURLScheme(
                    Some(ProtocolObject::from_ref(&*delegate)),
                    &NSString::from_str(WEBKIT_SCHEME),
                );
                let preferences = configuration.preferences();
                preferences.setElementFullscreenEnabled(false);
                preferences.setJavaScriptCanOpenWindowsAutomatically(false);
                close_the_screen(&preferences);
                let controller = configuration.userContentController();
                for script in scripts.list() {
                    add_script(&controller, script, mtm);
                }
                let web_view = PageView::new(mtm, parent.bounds(), &configuration);
                web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
                web_view.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
                if !start.user_agent.is_empty() {
                    web_view.setCustomUserAgent(Some(&NSString::from_str(&start.user_agent)));
                }
                // Only Safari's Develop menu opens the inspector (D-22).
                web_view.setInspectable(start.developer_mode);
                web_view.setUnderPageBackgroundColor(Some(&NSColor::blackColor()));
                web_view
            };
            // The surface's view behind it is black; see [`show`].
            web_view.setAlphaValue(0.0);
            web_view.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            // Before the view goes in, so that WebKit computes its activity with it: a page that is not active gets no
            // move without a button.
            if !DesktopSurface::count_as_key(wid) {
                tracing::warn!("the web view lies in no desktop surface, its page does not feel the mouse hover");
            }
            parent.addSubview(&web_view);
            // From here on the host takes the view out again when the page cannot be loaded.
            let host = Self {
                id,
                web_view,
                mouse: Mouse::new(),
                delegate,
                scripts: RefCell::new(scripts),
            };
            host.delegate.load(&host.web_view)?;
            Ok(host)
        })
    }

    /// Runs a script in the page.
    pub fn execute_script(&self, script: &str) {
        autoreleasepool(|_| run_script(&self.web_view, script));
    }

    /// Fits the web view to the surface's view again. The autoresizing mask follows it already; this covers a change
    /// that came without a resize of it.
    pub fn fit(&self) {
        autoreleasepool(|_| {
            // SAFETY: main thread (the host is not Send); the superview is the surface's engine view, which lives until
            // the host is closed, and it is retained while it is used.
            let Some(parent) = (unsafe { self.web_view.superview() }) else {
                tracing::warn!("the web view lies in no view");
                return;
            };
            self.web_view.setFrame(parent.bounds());
        });
    }

    /// Hides the view for a Heavy pause, whose picture the surface shows meanwhile, and suspends the page's media. The
    /// page and its state stay.
    pub fn hold(&self) {
        autoreleasepool(|_| {
            self.web_view.setHidden(true);
            // SAFETY: main thread (the host is not Send); no completion handler is given.
            unsafe { self.web_view.setAllMediaPlaybackSuspended_completionHandler(true, None) };
        });
    }

    /// Shows the view again after a Heavy pause and lets its media play, then sets `shown` once the page has run two
    /// animation frames, or cannot run them.
    pub fn release(&self, shown: &Arc<AtomicBool>) {
        autoreleasepool(|_| {
            self.web_view.setHidden(false);
            let shown = Arc::clone(shown);
            let done = RcBlock::new(move |_value: *mut AnyObject, _error: *mut NSError| {
                shown.store(true, Ordering::SeqCst);
            });
            // SAFETY: main thread (the host is not Send); the script is a constant without arguments, it runs in the main
            // frame in a world of its own, so no function of the page stands in for requestAnimationFrame, and the block
            // is copied until it was called.
            unsafe {
                self.web_view
                    .setAllMediaPlaybackSuspended_completionHandler(false, None);
                self.web_view
                    .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                        &NSString::from_str(TWO_FRAMES),
                        None,
                        None,
                        &WKContentWorld::defaultClientWorld(self.web_view.mtm()),
                        Some(&done),
                    );
            }
        });
    }

    /// Registers the scripts again with the volume `level` (0..=100), so the next document starts at it and keeps the other
    /// scripts, then gives the documents that exist the level.
    pub fn set_page_volume(&self, level: u8) {
        autoreleasepool(|_| {
            let mtm = self.web_view.mtm();
            let mut scripts = self.scripts.borrow_mut();
            // SAFETY: main thread (the host is not Send); the configuration is a copy that shares the controller of the
            // view's pages.
            let controller = unsafe { self.web_view.configuration().userContentController() };
            // SAFETY: main thread; only Sucrose registers scripts on this controller, and all of them are added again.
            unsafe { controller.removeAllUserScripts() };
            for script in scripts.set_volume(level) {
                add_script(&controller, script, mtm);
            }
            // Last: a document that starts from here on has the new script, and one that is there already is told now.
            run_script(&self.web_view, &pages::page_volume_script(level));
        });
    }

    /// Gives the page one event of the mouse or the keyboard as a real event of WebKit (06-CONTEXT D-11), which leaves
    /// the window out of it: the surface lets the mouse through and never has the keyboard. Before a key the web view
    /// becomes the first responder of that window, which gives the page the keyboard focus and brings nothing to the
    /// front.
    pub fn send_input(&self, event: &InputEvent) {
        autoreleasepool(|_| {
            let Some(window) = self.web_view.window() else {
                // Never the event's place or button (T-04-45).
                tracing::debug!("the web view is in no window, an input event is dropped");
                return;
            };
            match *event {
                InputEvent::KeyStroke(stroke) => {
                    focus(&window, &self.web_view);
                    give_key(&self.web_view, window.windowNumber(), &stroke);
                    return;
                }
                // The focus click is the focus alone here: no click is made up.
                InputEvent::FocusClick => {
                    focus(&window, &self.web_view);
                    return;
                }
                _ => {}
            }
            let Some(at) = event.position() else {
                return;
            };
            // AppKit knows where the window lies, and the web view where it lies in the window: a 2x display beside a 1x
            // one and one display's part of a Span need no arithmetic of their own.
            let (x, y) = sucrose_platform::macos::screen_point(at);
            let place = window.convertPointFromScreen(NSPoint::new(x, y));
            self.mouse.send(&self.web_view, window.windowNumber(), place, event);
        });
    }

    /// Stops the page and takes the web view out of the surface.
    pub fn close(self) {
        drop(self);
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            // SAFETY: main thread (the host is not Send); the web view is alive.
            unsafe {
                self.web_view.stopLoading();
                self.web_view.setNavigationDelegate(None);
                self.web_view.setUIDelegate(None);
            }
            self.web_view.removeFromSuperview();
            // Nothing is called on a request of a closed view, and a piece that is still read is thrown away.
            forget_if(|request| request.host == self.id);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    define_class!(
        // SAFETY: NSObject has no subclassing requirements and the class does not implement Drop.
        #[unsafe(super(NSObject))]
        #[name = "SucroseTestChallenge"]
        #[ivars = Retained<NSURLProtectionSpace>]
        struct Challenge;

        impl Challenge {
            #[unsafe(method_id(protectionSpace))]
            fn protection_space(&self) -> Retained<NSURLProtectionSpace> {
                self.ivars().clone()
            }
        }
    );

    define_class!(
        // SAFETY: NSObject has no subclassing requirements and the class does not implement Drop.
        #[unsafe(super(NSObject))]
        #[name = "SucroseTestStandIn"]
        #[ivars = Retained<Challenge>]
        struct StandIn;

        impl StandIn {
            /// As `WKObject` of WebKit does it for every message it has no method for.
            #[unsafe(method(forwardingTargetForSelector:))]
            fn target(&self, _message: Sel) -> *mut AnyObject {
                Retained::as_ptr(self.ivars()).cast_mut().cast()
            }
        }
    );

    /// WebKit's challenge has no method of its own for the message, so a look-up in its class finds nothing (CI run
    /// 51733164595: "method not found" ended the renderer of a debug build). What comes back is asked as usual.
    #[test]
    fn the_space_of_a_challenge_that_forwards_its_messages_is_read() {
        autoreleasepool(|_| {
            // SAFETY: a constant of Foundation that is never written.
            let method = unsafe { NSURLAuthenticationMethodServerTrust };
            let space = NSURLProtectionSpace::initWithHost_port_protocol_realm_authenticationMethod(
                NSURLProtectionSpace::alloc(),
                ns_string!("127.0.0.1"),
                443,
                Some(ns_string!("https")),
                None,
                Some(method),
            );
            let challenge = Challenge::alloc().set_ivars(space.clone());
            // SAFETY: -[NSObject init] takes no arguments and returns the initialised object.
            let challenge: Retained<Challenge> = unsafe { msg_send![super(challenge), init] };
            let stand_in = StandIn::alloc().set_ivars(challenge);
            // SAFETY: as above.
            let stand_in: Retained<StandIn> = unsafe { msg_send![super(stand_in), init] };
            assert!(
                stand_in.class().instance_method(sel!(protectionSpace)).is_none(),
                "the stand-in has the method itself, so this test shows nothing"
            );

            // SAFETY: only this one message is sent to it, which it forwards to an object that answers as a challenge does.
            let as_webkit_gives_it = unsafe { &*Retained::as_ptr(&stand_in).cast::<NSURLAuthenticationChallenge>() };
            let read = protection_space(as_webkit_gives_it).expect("a space");

            assert_eq!(Retained::as_ptr(&read), Retained::as_ptr(&space));
            assert!(read.authenticationMethod().isEqualToString(method));
            assert!(server_trust(&read).is_null(), "a space made by hand holds no trust");
        });
    }

    /// A debug build compares the types of every message with those of the method, and a difference would end the renderer:
    /// the one message of [`Delegate::accepted_trust`] that needs a real trust is compared here.
    #[test]
    fn a_credential_takes_the_trust_of_a_server() {
        let credentials = class!(NSURLCredential).metaclass();
        let checked = credentials.verify_sel::<(*const SecTrust,), *mut AnyObject>(sel!(credentialForTrust:));
        assert!(checked.is_ok(), "{checked:?}");
    }
}
