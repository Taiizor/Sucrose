//! The native save panel of macOS (SVC-07): the service's Create Log File. An `NSSavePanel` with the title as its message,
//! the given name in the name field and the Desktop as the first folder, shown as a window of its own on the main thread.
//! The calling thread waits, without a limit, until the person answered; a call from the main thread, which would wait for
//! itself, answers at once that nothing was chosen.
//!
//! The panel belongs to the process. Nothing waits for the calling thread, so a service that quits while the panel is open
//! ends both with the process. Whether the panel of an accessory application comes in front of other windows, and what
//! macOS asks before it shows the Desktop, can only be seen on a real Mac.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::{NSApplication, NSModalPanelWindowLevel, NSModalResponse, NSModalResponseOK, NSSavePanel};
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
/// `None` when the person cancels, the panel cannot be shown or the caller is the main thread. The main thread's run loop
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
    // The service has no window of its own in front: ask to be the active application, or the panel may open behind.
    NSApplication::sharedApplication(mtm).activate();
    let panel = NSSavePanel::savePanel(mtm);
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
    });
    // The service is an accessory application, with no Dock icon or Cmd+Tab entry: a panel that went behind another
    // window could not be brought back, and the next click of the menu is ignored while it is open. So it stays above the
    // ordinary windows.
    panel.setLevel(NSModalPanelWindowLevel);
    panel.beginWithCompletionHandler(&handler);
}
