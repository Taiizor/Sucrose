//! What a Heavy pause does to a web wallpaper's page, in the order both web engines carry it out (D-044, PERF-01,
//! PLAY-05): the page pauses first (Light), the engine then holds the page (CEF hides its window and freezes the page
//! lifecycle, WebView2 sets the view invisible and suspends it) once the surface has kept the picture, and a resume
//! releases the page before it plays again. While a page is paused nothing from the system reaches it (legacy: nothing is
//! sent while a condition is active): the engines ask [`PauseState`] before each data or volume push, and the newest
//! values are sent on resume. No OS code: the engines map each [`Step`] to their own calls.

/// One thing an engine does to its page for a pause or a resume, in the order given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Run the in-page pause script.
    PagePause,
    /// Run the in-page resume script.
    PageResume,
    /// Let go of the page's resources (the Heavy step): hide it and freeze or suspend it.
    Hold,
    /// Undo [`Step::Hold`]: thaw or resume the page and show it again.
    Release,
}

/// Where a web page is between pauses and resumes, as the surface thread's pump sees the commands in their queue order.
#[derive(Debug, Default)]
pub struct PauseState {
    paused: bool,
    held: bool,
    data_waiting: bool,
    volume_waiting: bool,
}

impl PauseState {
    /// Whether the page is paused (at either level).
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Whether the Heavy step was applied and not yet released.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// The steps for a pause (`paused`, Heavy when `heavy`) or a resume.
    pub fn apply(&mut self, paused: bool, heavy: bool) -> Vec<Step> {
        let mut steps = Vec::new();
        if paused {
            if !self.paused {
                steps.push(Step::PagePause);
            }
            if heavy && !self.held {
                steps.push(Step::Hold);
                self.held = true;
            }
            self.paused = true;
        } else {
            if self.held {
                steps.push(Step::Release);
                self.held = false;
            }
            steps.push(Step::PageResume);
            self.paused = false;
        }
        steps
    }

    /// Whether a data push may run now; when the page is paused it is remembered for the resume.
    pub fn data_now(&mut self) -> bool {
        if self.paused {
            self.data_waiting = true;
        }
        !self.paused
    }

    /// Whether a volume call may run now; when the page is paused it is remembered for the resume.
    pub fn volume_now(&mut self) -> bool {
        if self.paused {
            self.volume_waiting = true;
        }
        !self.paused
    }

    /// What waited while the page was paused, as (data, volume), once the page plays again; nothing while it is paused.
    pub fn take_waiting(&mut self) -> (bool, bool) {
        if self.paused {
            return (false, false);
        }
        (
            std::mem::take(&mut self.data_waiting),
            std::mem::take(&mut self.volume_waiting),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_pause_pauses_the_page_only_and_a_resume_plays_it_again() {
        let mut state = PauseState::default();

        assert_eq!(state.apply(true, false), [Step::PagePause]);
        assert_eq!(state.apply(false, false), [Step::PageResume]);
    }

    #[test]
    fn a_heavy_pause_after_the_light_one_only_holds_the_page() {
        let mut state = PauseState::default();
        state.apply(true, false);

        assert_eq!(state.apply(true, true), [Step::Hold]);
        assert!(state.is_held());
    }

    #[test]
    fn a_heavy_pause_of_a_playing_page_pauses_it_first_and_holds_it_after() {
        let mut state = PauseState::default();

        assert_eq!(state.apply(true, true), [Step::PagePause, Step::Hold]);
    }

    #[test]
    fn a_heavy_resume_releases_the_page_before_the_resume_script() {
        let mut state = PauseState::default();
        state.apply(true, true);

        assert_eq!(state.apply(false, true), [Step::Release, Step::PageResume]);
        assert!(!state.is_held());
        assert!(!state.is_paused());
    }

    #[test]
    fn a_pause_of_a_held_page_changes_nothing_and_is_held_once() {
        let mut state = PauseState::default();
        state.apply(true, true);

        assert!(state.apply(true, false).is_empty(), "a Light pause of a held page");
        assert!(state.apply(true, true).is_empty(), "a second Heavy pause");
        assert!(state.is_held());
    }

    #[test]
    fn nothing_reaches_the_page_while_paused_and_the_newest_values_follow_the_resume() {
        let mut state = PauseState::default();
        assert!(state.data_now(), "a playing page gets its data");
        assert!(state.volume_now());

        state.apply(true, false);
        assert!(!state.data_now(), "a paused page gets no data");
        assert!(!state.data_now());
        assert!(!state.volume_now());
        assert_eq!(
            state.take_waiting(),
            (false, false),
            "nothing is handed out while paused"
        );

        state.apply(false, false);
        assert_eq!(state.take_waiting(), (true, true), "both are sent on resume");
        assert_eq!(state.take_waiting(), (false, false), "once");
    }

    #[test]
    fn a_paused_page_that_asked_for_nothing_has_nothing_waiting_on_resume() {
        let mut state = PauseState::default();
        state.apply(true, true);
        state.apply(false, true);

        assert_eq!(state.take_waiting(), (false, false));
    }
}
