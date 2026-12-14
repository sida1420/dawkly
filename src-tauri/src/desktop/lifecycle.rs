use super::Presentation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosePolicy {
    Hide,
    Destroy,
}

#[derive(Default)]
enum Destruction {
    #[default]
    Idle,
    Requested,
    Observed,
}

impl Destruction {
    fn is_pending(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    fn begin(&mut self) {
        *self = Self::Requested;
    }

    fn observe_window_destroyed(&mut self) {
        if matches!(self, Self::Requested) {
            *self = Self::Observed;
        }
    }

    fn take_observed(&mut self) -> bool {
        if matches!(self, Self::Observed) {
            *self = Self::Idle;
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
pub(super) struct Lifecycle {
    pub(super) presentation: Presentation,
    pub(super) creating: bool,
    pub(super) exiting: bool,
    ready: bool,
    pending_close: Option<ClosePolicy>,
    destruction: Destruction,
    reopen_requested: bool,
}

impl Lifecycle {
    pub(super) fn next_presentation(&mut self, active: bool) -> Presentation {
        self.presentation.id += 1;
        self.presentation.active = active;
        self.ready = false;
        self.presentation
    }

    pub(super) fn can_open_now(&mut self) -> bool {
        if self.exiting || self.creating {
            return false;
        }
        if self.pending_close.is_some() || self.destruction.is_pending() {
            self.reopen_requested = true;
            return false;
        }
        true
    }

    pub(super) fn begin_close(&mut self, policy: ClosePolicy) -> Option<Presentation> {
        if self.exiting || !self.presentation.active || self.pending_close.is_some() {
            return None;
        }
        self.pending_close = Some(policy);
        Some(self.next_presentation(false))
    }

    pub(super) fn take_close(&mut self, id: u32) -> Option<ClosePolicy> {
        if self.exiting || self.presentation.id != id {
            return None;
        }
        let policy = self.pending_close.take()?;
        if policy == ClosePolicy::Destroy {
            self.destruction.begin();
        }
        Some(policy)
    }

    // Reopening, even if followed by another close, invalidates the old timer.
    pub(super) fn release_hidden(&mut self, id: u32) -> bool {
        if self.exiting
            || self.creating
            || self.presentation.active
            || self.presentation.id != id
            || self.pending_close.is_some()
            || self.destruction.is_pending()
        {
            return false;
        }
        self.destruction.begin();
        true
    }

    pub(super) fn settle_close(&mut self) -> bool {
        self.destruction = Destruction::Idle;
        self.take_reopen()
    }

    pub(super) fn observe_destroy(&mut self, another_window: bool) -> bool {
        self.destruction.observe_window_destroyed();
        // Tauri emits no implicit exit event while another window is still present.
        another_window && self.destruction.take_observed() && self.take_reopen()
    }

    pub(super) fn retain_after_destroy(&mut self, popup_dismissed: bool) -> bool {
        let main_destroyed = self.destruction.take_observed();
        main_destroyed || popup_dismissed
    }

    pub(super) fn take_reopen(&mut self) -> bool {
        std::mem::take(&mut self.reopen_requested)
    }

    pub(super) fn mark_ready(&mut self, id: u32) -> bool {
        if self.exiting || self.ready || !self.presentation.active || self.presentation.id != id {
            return false;
        }
        self.ready = true;
        true
    }

    pub(super) fn stop(&mut self) -> bool {
        if self.exiting {
            return false;
        }
        self.exiting = true;
        self.pending_close = None;
        self.settle_close();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_release_only_targets_the_still_hidden_presentation() {
        let mut state = Lifecycle::default();
        state.next_presentation(true);
        let first = state.begin_close(ClosePolicy::Hide).unwrap();
        assert!(!state.release_hidden(first.id));
        state.take_close(first.id);
        state.settle_close();
        state.next_presentation(true);
        assert!(!state.release_hidden(first.id));
        let second = state.begin_close(ClosePolicy::Hide).unwrap();
        state.take_close(second.id);
        state.settle_close();
        assert!(!state.release_hidden(first.id));
        assert!(state.release_hidden(second.id));
        assert!(!state.release_hidden(second.id));
        assert!(!state.can_open_now());
        assert!(!state.observe_destroy(false));
        assert!(state.retain_after_destroy(false));
        assert!(state.take_reopen());
        state.stop();
        assert!(!state.release_hidden(second.id));
    }

    #[test]
    fn hiding_settles_a_queued_reopen_without_arming_process_retention() {
        let mut lifecycle = Lifecycle::default();
        lifecycle.next_presentation(true);
        let close = lifecycle.begin_close(ClosePolicy::Hide).unwrap();
        assert!(!lifecycle.can_open_now());
        assert_eq!(lifecycle.take_close(close.id), Some(ClosePolicy::Hide));
        assert!(lifecycle.settle_close());
        assert!(lifecycle.can_open_now());
        assert!(!lifecycle.retain_after_destroy(false));
    }

    #[test]
    fn only_observed_deliberate_destruction_can_keep_the_process_resident() {
        let mut lifecycle = Lifecycle::default();
        lifecycle.next_presentation(true);
        let close = lifecycle.begin_close(ClosePolicy::Destroy).unwrap();
        assert_eq!(lifecycle.take_close(close.id), Some(ClosePolicy::Destroy));
        assert!(!lifecycle.retain_after_destroy(false));
        assert!(!lifecycle.observe_destroy(false));
        assert!(lifecycle.retain_after_destroy(false));
        assert!(!lifecycle.retain_after_destroy(false));
    }

    #[test]
    fn destroy_with_a_popup_settles_without_waiting_for_an_app_exit() {
        let mut lifecycle = Lifecycle::default();
        let showing = lifecycle.next_presentation(true);
        let closing = lifecycle.begin_close(ClosePolicy::Destroy).unwrap();
        assert!(!lifecycle.mark_ready(showing.id));
        assert_eq!(lifecycle.take_close(showing.id), None);
        assert!(!lifecycle.can_open_now());
        assert_eq!(lifecycle.take_close(closing.id), Some(ClosePolicy::Destroy));
        assert_eq!(lifecycle.take_close(closing.id), None);
        assert!(lifecycle.observe_destroy(true));
        assert!(lifecycle.can_open_now());
        assert!(!lifecycle.retain_after_destroy(false));
    }
}
