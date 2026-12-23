//! One block observer of a notification center, removed when dropped. It runs on the main operation queue, or, for a
//! notification AppKit acts on right after posting it, on the posting thread.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSOperationQueue, NSString,
};

/// The notification center a name is posted on.
#[derive(Debug, Clone, Copy)]
pub(super) enum Center {
    /// The process's own center, where AppKit posts.
    Default,
    /// The center of the shared NSWorkspace: the session, sleep, wake and the power-off notice.
    Workspace,
    /// The notifications of other processes of this user: lock and the screen saver.
    Distributed,
}

impl Center {
    fn get(self) -> Retained<NSNotificationCenter> {
        match self {
            Self::Default => NSNotificationCenter::defaultCenter(),
            Self::Workspace => NSWorkspace::sharedWorkspace().notificationCenter(),
            Self::Distributed => Retained::into_super(NSDistributedNotificationCenter::defaultCenter()),
        }
    }
}

/// A subscription to one notification name. It is made, and has to be dropped, on the main thread.
#[derive(Debug)]
pub(super) struct Observer {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Observer {
    /// Calls `handler` on the main thread whenever `name` is posted on `center`. The handler may drop this observer.
    pub(super) fn new(center: Center, name: &NSString, handler: impl Fn() + 'static) -> Self {
        debug_assert!(MainThreadMarker::new().is_some(), "observers belong to the main thread");
        let center = center.get();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| handler());
        // SAFETY: no object filter; the queue is the main one, so the block, whose captures need not be `Send`, is made
        // and only ever run on the main thread, whatever thread posts.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &block,
            )
        };
        Self { center, token }
    }

    /// Calls `handler` inside the post, on the thread that posts: with no queue Foundation documents that the block
    /// has run before the post returns. For a notification whose sender goes on to ask about it in the same call. The
    /// handler may run on any thread.
    pub(super) fn on_posting_thread(
        center: Center,
        name: &NSString,
        handler: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        debug_assert!(MainThreadMarker::new().is_some(), "observers belong to the main thread");
        let center = center.get();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| handler());
        // SAFETY: no object filter and no queue, so the block runs on whatever thread posts; its captures are
        // `Send + Sync`.
        let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
        Self { center, token }
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        // SAFETY: the token is what this center returned for the block observer and is removed once.
        unsafe { self.center.removeObserver((*self.token).as_ref()) };
    }
}
