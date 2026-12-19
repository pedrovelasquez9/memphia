//! Cadence per connection. Clients share neither counters nor credentials.
use std::num::NonZeroU16;

pub struct Cadence {
    every: NonZeroU16,
    since_checkpoint: u16,
}

impl Cadence {
    pub fn new(every: NonZeroU16) -> Self {
        Self {
            every,
            since_checkpoint: 0,
        }
    }

    /// Only completed calls count. A memory does not replace progress.
    pub fn due(&mut self, checkpoint: bool) -> bool {
        if checkpoint {
            self.since_checkpoint = 0;
            return false;
        }
        self.since_checkpoint += 1;
        if self.since_checkpoint == self.every.get() {
            self.since_checkpoint = 0;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resets_after_save_and_after_reminder() {
        let mut cadence = Cadence::new(NonZeroU16::new(2).unwrap());
        for (saved, due) in [
            (false, false),
            (true, false),
            (false, false),
            (false, true),
            (false, false),
        ] {
            assert_eq!(cadence.due(saved), due);
        }
    }
}
