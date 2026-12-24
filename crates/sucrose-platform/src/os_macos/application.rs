//! The application object of the service and the renderers: a subclass of NSApplication that answers what CEF asks of
//! the process's application object, whether or not CEF is loaded.
//!
//! The first class that is sent `sharedApplication` decides the class of that object for good, and a renderer makes it
//! before it knows that it may load CEF. So the message loop takes the object from [`shared`] and nothing asks AppKit for
//! it before the loop exists. CEF asks for three protocols by name: they are declared here, and the framework, loaded
//! later, finds them under the same names.

use std::{cell::Cell, ffi::CStr, ptr, sync::Once};

use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, ffi, msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyProtocol, Bool, NSObjectProtocol as _, ProtocolBuilder},
    sel,
};
use objc2_app_kit::{NSApplication, NSEvent};

define_class!(
    // SAFETY: NSApplication may be subclassed. `init` and `sendEvent:` hand on to the superclass, and the class does not
    // implement Drop.
    #[unsafe(super(NSApplication))]
    #[thread_kind = MainThreadOnly]
    #[name = "SucroseApplication"]
    #[ivars = Cell<bool>]
    #[derive(Debug)]
    struct SucroseApplication;

    impl SucroseApplication {
        // SAFETY: the signature of -[NSObject init], which +sharedApplication sends to the object it has allocated, on
        // the main thread.
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(Cell::new(false));
            // SAFETY: -[NSApplication init] takes no arguments and returns the initialised object.
            unsafe { msg_send![super(this), init] }
        }

        // SAFETY: the signature AppKit declares for -sendEvent:.
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            // A pool for each event: nothing autoreleased while it is handled may keep an object alive afterwards (CEF
            // closes a browser only when its view is deallocated).
            autoreleasepool(|_| {
                let handling = self.ivars();
                // Put back and not cleared: an event sent while one is handled must not end the outer one.
                let previous = handling.replace(true);
                // SAFETY: the superclass's own method with the argument it was given; `self` is alive for the call, on
                // the main thread.
                let () = unsafe { msg_send![super(self), sendEvent: event] };
                handling.set(previous);
            });
        }

        // SAFETY: the signature of the method of CrAppProtocol.
        #[unsafe(method(isHandlingSendEvent))]
        fn is_handling_send_event(&self) -> bool {
            self.ivars().get()
        }

        // SAFETY: the signature of the method of CrAppControlProtocol.
        #[unsafe(method(setHandlingSendEvent:))]
        fn set_handling_send_event(&self, handling: bool) {
            self.ivars().set(handling);
        }
    }
);

/// The runtime's protocol of this name, else one declared here that adopts `adopts` and holds what `declare` adds.
fn protocol(
    name: &CStr,
    adopts: Option<&AnyProtocol>,
    declare: impl FnOnce(&mut ProtocolBuilder),
) -> Option<&'static AnyProtocol> {
    if let Some(known) = AnyProtocol::get(name) {
        return Some(known);
    }
    let Some(mut builder) = ProtocolBuilder::new(name) else {
        // Declared between the two calls.
        return AnyProtocol::get(name);
    };
    if let Some(adopted) = adopts {
        builder.add_protocol(adopted);
    }
    declare(&mut builder);
    Some(builder.register())
}

/// Makes the class conform to CrAppProtocol, CrAppControlProtocol and CefAppProtocol, once. The runtime compares
/// protocols by name, so CEF's own declarations mean the same ones.
fn conform(_mtm: MainThreadMarker) {
    static CONFORMED: Once = Once::new();
    CONFORMED.call_once(|| {
        let handling = protocol(c"CrAppProtocol", None, |builder| {
            builder.add_method_description::<(), Bool>(sel!(isHandlingSendEvent), true);
        });
        let control = protocol(c"CrAppControlProtocol", handling, |builder| {
            builder.add_method_description::<(Bool,), ()>(sel!(setHandlingSendEvent:), true);
        });
        let cef = protocol(c"CefAppProtocol", control, |_| {});
        let class = ptr::from_ref(<SucroseApplication as ClassType>::class()).cast_mut();
        for protocol in [handling, control, cef].into_iter().flatten() {
            // SAFETY: the class and the protocol are registered and live as long as the process. This runs on the main
            // thread, before the class makes its object.
            unsafe { ffi::class_addProtocol(class, protocol) };
        }
    });
}

/// The process's application object, made as a `SucroseApplication` when there is none yet. A process that has one of
/// another class (made by something that asked AppKit first) keeps it, and CEF cannot run there.
pub(super) fn shared(mtm: MainThreadMarker) -> Retained<NSApplication> {
    conform(mtm);
    // SAFETY: +sharedApplication of a subclass returns the application object of the process and makes one of this class
    // when there is none. It is sent on the main thread (`mtm`), and the object lives as long as the process.
    let app: Retained<NSApplication> =
        unsafe { msg_send![<SucroseApplication as ClassType>::class(), sharedApplication] };
    if !app.isKindOfClass(<SucroseApplication as ClassType>::class()) {
        static REPORTED: Once = Once::new();
        REPORTED.call_once(|| {
            tracing::error!(
                class = ?app.class().name(),
                "the application object was made before SucroseApplication: CEF cannot run in this process"
            );
        });
    }
    app
}
