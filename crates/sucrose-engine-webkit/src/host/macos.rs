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
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchRetained, DispatchTime, MainThreadBound};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSColor, NSView};
use objc2_foundation::{
    NSData, NSDictionary, NSError, NSHTTPURLResponse, NSInteger, NSString, NSURL, NSURLErrorDomain,
    NSURLErrorResourceUnavailable, NSURLRequest, ns_string,
};
use objc2_web_kit::{
    WKAudiovisualMediaTypes, WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType, WKURLSchemeHandler, WKURLSchemeTask,
    WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use sucrose_engine_web::{
    origin::{self, Origin, WEBKIT_SCHEME},
    serve::{self, Content, Reply},
};
use sucrose_platform::input::InputEvent;

use super::{HostError, HostStart, LoadedHook, Page, PageCallsHook};

/// The most bytes of a file read and handed to WebKit at once.
const PIECE: u64 = 1024 * 1024;

/// How long after a page's content began to arrive the view is shown even though the load has not finished: a page
/// with a request that never ends must not stay black.
const SHOW_AFTER_COMMIT: Duration = Duration::from_secs(2);

/// The status of a load whose response says nothing else: what a page of the scheme that was served has, and a document
/// that was handed to the web view.
const SERVED: i32 = 200;

/// `NSURLErrorCancelled`: a load another one replaced.
const CANCELLED: NSInteger = -999;

/// How often in a row the YouTube document is loaded again in place of a load of its address, without one that
/// finished in between.
const DOCUMENT_RELOADS: u8 = 3;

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
    /// What the web view shows.
    page: Page,
    /// The YouTube document was just handed to the web view, so the next load of its address is that one.
    own_load: Cell<bool>,
    /// The loads of the document's address replaced by the document since the last finished load.
    reloads: Cell<u8>,
    page_calls: PageCallsHook,
    on_loaded: LoadedHook,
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
        (ivars.on_loaded)(&url, status);
        show(web_view);
    }

    /// A main-frame load failed: logged by its code only (no address and no path), and reported with status 0.
    fn load_failed(&self, web_view: &WKWebView, error: &NSError) {
        let domain = error.domain().to_string();
        let code = error.code();
        // A load another one replaced, or one a policy stopped, is no failed page.
        if (domain == "NSURLErrorDomain" && code == CANCELLED) || (domain == "WebKitErrorDomain" && code == 102) {
            tracing::debug!(domain = %domain, code, "a load was given up");
            return;
        }
        tracing::warn!(domain = %domain, code, "page load failed");
        self.ivars().status.set(SERVED);
        (self.ivars().on_loaded)("", 0);
        show(web_view);
    }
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

/// A script that runs in every frame of every new document, before the page's own scripts.
fn add_script(configuration: &WKWebViewConfiguration, script: &str, mtm: MainThreadMarker) {
    // SAFETY: main thread; the string is copied, and the controller retains the script.
    unsafe {
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
            WKUserScript::alloc(mtm),
            &NSString::from_str(script),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
        );
        configuration.userContentController().addUserScript(&script);
    }
}

/// The web view of one wallpaper, a child of the surface's engine view that follows its size.
pub struct Host {
    id: u64,
    web_view: Retained<WKWebView>,
    /// The navigation delegate, which the web view holds weakly.
    delegate: Retained<Delegate>,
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
                    page: start.page.clone(),
                    own_load: Cell::new(false),
                    reloads: Cell::new(0),
                    page_calls: start.page_calls.clone(),
                    on_loaded: start.on_loaded.clone(),
                },
            );
            // SAFETY: main thread; every object is new or a part of the new configuration, the values are plain, and
            // the handler and the delegate are kept by the configuration and by the host.
            let web_view = unsafe {
                let configuration = WKWebViewConfiguration::new(mtm);
                // Nothing a page stores is kept yet; the lasting store of a data folder comes with its identifier.
                configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
                configuration.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::None);
                configuration.setURLSchemeHandler_forURLScheme(
                    Some(ProtocolObject::from_ref(&*delegate)),
                    &NSString::from_str(WEBKIT_SCHEME),
                );
                let preferences = configuration.preferences();
                preferences.setElementFullscreenEnabled(false);
                preferences.setJavaScriptCanOpenWindowsAutomatically(false);
                for script in [&start.document_start_script, &start.page_volume_shim]
                    .into_iter()
                    .flatten()
                {
                    add_script(&configuration, script, mtm);
                }
                let web_view =
                    WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), parent.bounds(), &configuration);
                web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
                web_view.setUnderPageBackgroundColor(Some(&NSColor::blackColor()));
                web_view
            };
            // The surface's view behind it is black; see [`show`].
            web_view.setAlphaValue(0.0);
            web_view.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            parent.addSubview(&web_view);
            // From here on the host takes the view out again when the page cannot be loaded.
            let host = Self { id, web_view, delegate };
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

    /// Hides the view for a Heavy pause; the surface then shows the picture it kept.
    pub fn hold(&self) {
        self.web_view.setHidden(true);
    }

    /// Shows the view again after a Heavy pause.
    pub fn release(&self) {
        self.web_view.setHidden(false);
    }

    /// No input reaches a page on macOS yet (Round D), as with CEF.
    pub fn send_input(&self, _event: &InputEvent) {}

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
            }
            self.web_view.removeFromSuperview();
            // Nothing is called on a request of a closed view, and a piece that is still read is thrown away.
            forget_if(|request| request.host == self.id);
        });
    }
}
