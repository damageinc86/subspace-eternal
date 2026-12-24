//! Trying out a new idea on one team only: put `trial::on(freq)` in front of
//! it, play matches with the match tester's `--trial`
//! (`examples/warzone_match.rs`), then keep the idea or drop it, and take
//! the switch out again. In the game itself it is always off.

use std::cell::Cell;

thread_local! {
    static TEAM: Cell<Option<u16>> = const { Cell::new(None) };
}

/// Does team `freq` have the idea on trial?
pub fn on(freq: u16) -> bool {
    TEAM.get() == Some(freq)
}

/// Give it to `team` in matches played on this thread.
pub fn give(team: Option<u16>) {
    TEAM.set(team);
}

#[cfg(test)]
mod tests {
    #[test]
    fn off_unless_given_and_only_for_that_team() {
        assert!(!super::on(0) && !super::on(1));
        super::give(Some(1));
        assert!(!super::on(0) && super::on(1));
        super::give(None);
        assert!(!super::on(1));
    }
}
