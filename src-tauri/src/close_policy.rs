#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosePolicy {
    Hide,
    Destroy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    Minimize,
    Hide,
    Destroy,
}

impl ClosePolicy {
    pub fn action(self, tray_available: bool) -> CloseAction {
        match (tray_available, self) {
            (false, _) => CloseAction::Minimize,
            (true, Self::Hide) => CloseAction::Hide,
            (true, Self::Destroy) => CloseAction::Destroy,
        }
    }
}

#[derive(Default)]
pub enum Destruction {
    #[default]
    Idle,
    Requested,
    Observed,
}

impl Destruction {
    pub fn is_pending(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    pub fn begin(&mut self) {
        *self = Self::Requested;
    }

    pub fn observe_window_destroyed(&mut self) {
        if matches!(self, Self::Requested) {
            *self = Self::Observed;
        }
    }

    pub fn finish_implicit_exit(&mut self) -> bool {
        matches!(std::mem::take(self), Self::Observed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_availability_overrides_both_close_policies() {
        for policy in [ClosePolicy::Hide, ClosePolicy::Destroy] {
            assert_eq!(policy.action(false), CloseAction::Minimize);
        }
        assert_eq!(ClosePolicy::Hide.action(true), CloseAction::Hide);
        assert_eq!(ClosePolicy::Destroy.action(true), CloseAction::Destroy);
    }

    #[test]
    fn only_observed_deliberate_destruction_can_keep_the_process_resident() {
        assert!(!Destruction::default().finish_implicit_exit());
        let mut destruction = Destruction::default();
        destruction.begin();
        assert!(!destruction.finish_implicit_exit());
        destruction.begin();
        destruction.observe_window_destroyed();
        assert!(destruction.finish_implicit_exit());
        assert!(!destruction.finish_implicit_exit());
    }
}
