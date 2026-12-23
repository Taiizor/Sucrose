//! What macOS tells the loop about the session, without any OS call, so the tests run on every build host.

use crate::LoopEvent;

/// What a request to quit becomes, and whether AppKit may end the process at once. `power_off`: the workspace announced
/// a log out, restart or shutdown before. Then the OS is waiting, so the answer is yes and the handler has only this
/// call; else the request is refused and the handler closes what it owns first.
pub(crate) fn on_terminate(power_off: bool) -> (LoopEvent, bool) {
    if power_off {
        (LoopEvent::EndSession, true)
    } else {
        (LoopEvent::Quit, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_out_ends_now_and_any_other_quit_closes_first() {
        assert_eq!(on_terminate(true), (LoopEvent::EndSession, true));
        assert_eq!(on_terminate(false), (LoopEvent::Quit, false));
    }
}
