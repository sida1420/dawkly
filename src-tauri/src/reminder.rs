use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Both,
    Toast,
    Wav,
}

#[derive(Clone, Copy)]
pub struct Deadline {
    pub id: u64,
    pub at: Instant,
    delivery: Delivery,
}

#[derive(Default)]
pub struct Reminder {
    next_id: u64,
    pending: Option<Deadline>,
}

impl Reminder {
    pub fn arm(&mut self, now: Instant, delivery: Delivery) -> Deadline {
        self.next_id += 1;
        let deadline = Deadline {
            id: self.next_id,
            at: now + Duration::from_secs(10),
            delivery,
        };
        self.pending = Some(deadline);
        deadline
    }

    pub fn take_due(&mut self, id: u64, now: Instant) -> Option<Delivery> {
        let deadline = self.pending?;
        if deadline.id != id || deadline.at > now {
            return None;
        }
        self.pending = None;
        Some(deadline.delivery)
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rearming_replaces_the_previous_deadline_and_fires_once() {
        let mut reminder = Reminder::default();
        let now = Instant::now();
        let old = reminder.arm(now, Delivery::Toast);
        let newer = reminder.arm(now + Duration::from_secs(2), Delivery::Both);
        assert_eq!(reminder.take_due(old.id, old.at), None);
        assert_eq!(reminder.take_due(newer.id, old.at), None);
        assert_eq!(reminder.take_due(newer.id, newer.at), Some(Delivery::Both));
        assert_eq!(reminder.take_due(newer.id, newer.at), None);
    }

    #[test]
    fn cancellation_discards_pending_delivery() {
        let mut reminder = Reminder::default();
        let pending = reminder.arm(Instant::now(), Delivery::Wav);
        reminder.cancel();
        assert_eq!(reminder.take_due(pending.id, pending.at), None);
    }
}
