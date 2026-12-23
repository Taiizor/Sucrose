//! The native save panel of macOS (SVC-07): the service's Create Log File. An `NSSavePanel` with the title as its message,
//! the given name in the name field and the Desktop as the first folder, shown as a window of its own on the main thread.
//! The calling thread waits, without a limit, until the person answered; a call from the main thread, which would wait for
//! itself, answers at once that nothing was chosen.
//!
//! The panel belongs to the process. Nothing waits for the calling thread, so a service that quits while the panel is open
//! ends both with the process. The service is an accessory application, so the panel stays above the ordinary windows and
//! the application that was in front gets the activation back when it closes. Whether the panel comes in front, whether
//! the typing goes back, and what macOS asks before it shows the Desktop, can only be seen on a real Mac.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    ClassType, MainThreadMarker, msg_send,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSModalPanelWindowLevel, NSModalResponse, NSModalResponseOK,
    NSRunningApplication, NSSavePanel, NSWorkspace,
};
use objc2_foundation::{NSArray, NSString, NSURL};

use super::shell;
use crate::save_name::{filter_extensions, with_filter_extension};

/// What the panel is asked with.
struct Request {
    title: String,
    filter: String,
    default_name: String,
    folder: Option<PathBuf>,
}

/// Shows the panel on the main thread and returns the chosen path, with the filter's extension on a name without it, or
/// `None` when the person cancels, macOS cannot make the panel (with a warning) or the caller is the main thread. The main thread's run loop
/// has to be running, as it is in the service.
pub(crate) fn pick_save_path(title: &str, filter: &str, default_name: &str) -> Option<PathBuf> {
    if MainThreadMarker::new().is_some() {
        tracing::warn!("the save panel cannot be asked for on the main thread, which would wait for itself");
        return None;
    }
    let request = Request {
        title: title.to_owned(),
        filter: filter.to_owned(),
        default_name: default_name.to_owned(),
        folder: shell::home_folder().map(|home| home.join("Desktop")),
    };
    let (answer, answered) = mpsc::channel();
    DispatchQueue::main().exec_async(move || {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        autoreleasepool(|_| show(mtm, request, answer));
    });
    // A sender that was dropped without an answer counts as a cancel.
    answered.recv().ok().flatten()
}

/// Puts the panel up and returns at once; its completion handler answers.
fn show(mtm: MainThreadMarker, request: Request, answer: mpsc::Sender<Option<PathBuf>>) {
    // Who is in front now gets the activation back when the panel closes ([`hand_back`]).
    let previous = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .filter(|application| *application != NSRunningApplication::currentApplication());
    // The service has no window of its own in front: ask to be the active application, or the panel may open behind.
    NSApplication::sharedApplication(mtm).activate();
    let Some(panel) = new_panel(mtm) else {
        tracing::warn!("macOS could not make the save panel");
        // The receiver is gone only with its thread.
        let _ = answer.send(None);
        if let Some(previous) = &previous {
            hand_back(previous);
        }
        return;
    };
    panel.setMessage(Some(&NSString::from_str(&request.title)));
    panel.setNameFieldStringValue(&NSString::from_str(&request.default_name));
    panel.setCanCreateDirectories(true);
    if let Some(folder) = request
        .folder
        .as_deref()
        .and_then(|folder: &Path| NSURL::from_directory_path(folder))
    {
        panel.setDirectoryURL(Some(&folder));
    }
    let types: Vec<_> = filter_extensions(&request.filter)
        .iter()
        .map(|extension| NSString::from_str(extension))
        .collect();
    if !types.is_empty() {
        // The panel then puts the extension on the name itself, so its question before it replaces a file is about the
        // name that is written.
        #[allow(
            deprecated,
            reason = "its replacement takes UTType, of a framework no crate of the workspace binds"
        )]
        panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&types)));
    }
    let asked = panel.clone();
    let filter = request.filter;
    let handler = RcBlock::new(move |response: NSModalResponse| {
        let path = (response == NSModalResponseOK)
            .then(|| asked.URL().and_then(|url| url.to_file_path()))
            .flatten()
            .map(|path| with_filter_extension(path, &filter));
        // The receiver is gone only with its thread.
        let _ = answer.send(path);
        if let Some(previous) = &previous {
            hand_back(previous);
        }
    });
    // The service is an accessory application, with no Dock icon or Cmd+Tab entry: a panel that went behind another
    // window could not be brought back, and the next click of the menu is ignored while it is open. So it stays above the
    // ordinary windows.
    panel.setLevel(NSModalPanelWindowLevel);
    panel.beginWithCompletionHandler(&handler);
}

/// `+[NSSavePanel savePanel]`, which AppKit can answer with nil: it makes the panel with the help of a service of its
/// own, and on a slow hosted Mac the call ended without one after a minute. The binding of `objc2-app-kit` panics on
/// nil, and a panic inside a block of the main queue ends the process. It is not asked a second time: the call holds the
/// main thread for as long as it takes.
fn new_panel(_on_the_main_thread: MainThreadMarker) -> Option<Retained<NSSavePanel>> {
    // SAFETY: the class method takes no argument and returns an autoreleased panel or nil. It is asked on the main
    // thread, which the marker shows.
    unsafe { msg_send![NSSavePanel::class(), savePanel] }
}

/// Gives the activation back to `previous`, the application that was in front before the panel. An accessory application
/// that stays active after its panel closed has no window, so what the person types next would go nowhere. Nothing is
/// done when the person has moved to another application meanwhile.
fn hand_back(previous: &NSRunningApplication) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let application = NSApplication::sharedApplication(mtm);
    if !application.isActive() {
        return;
    }
    // Cooperative activation (macOS 14, the minimum): the active application yields, then the other one takes over.
    application.yieldActivationToApplication(previous);
    let taken = previous.activateFromApplication_options(
        &NSRunningApplication::currentApplication(),
        NSApplicationActivationOptions::empty(),
    );
    if !taken {
        tracing::debug!("the application that was in front did not take the activation back");
    }
}
