//! Keeps clicks and changes of the focus behind the keys typed before them.
//!
//! An input method gives a key back later than it got it, and the X server knows nothing of that:
//! a click made after the key is already in the queue by then. An application that puts the text
//! where the focus is would put the key into what was clicked, so a click has to wait until the
//! input method has answered the key presses that were filtered before it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How long an input method may take to answer a key press before a click goes ahead, counted from
/// its last answer: it has the next key only when the application is done with the one before.
///
/// It may also say nothing at all, as for a key that it takes without a change to its text.
const ANSWER_LIMIT: Duration = Duration::from_millis(500);

/// How long somebody who goes on typing can put off a new input context.
const SWITCH_LIMIT: Duration = Duration::from_secs(2);

/// A key that `XFilterEvent` took for the input method.
#[derive(Debug)]
struct FilteredKey {
    serial: u64,
    keycode: u32,
    pressed: bool,
    since: Instant,
}

/// The keys that are with the input method, and the events that wait for them.
#[derive(Debug)]
pub struct ImeOrder<T> {
    /// In the order they were filtered, which is also the order they are answered in.
    keys: VecDeque<FilteredKey>,
    /// Every event with the serial of the last key press before it.
    held: VecDeque<(u64, T)>,
    next_serial: u64,
    /// When the application had the last answer.
    answered: Option<Instant>,
    /// Since when a new input context is wanted.
    switch_wanted: Option<Instant>,
}

impl<T> ImeOrder<T> {
    pub fn new() -> Self {
        Self {
            keys: VecDeque::new(),
            held: VecDeque::new(),
            next_serial: 0,
            answered: None,
            switch_wanted: None,
        }
    }

    /// The input method took a key.
    pub fn key_filtered(&mut self, keycode: u32, pressed: bool, now: Instant) {
        self.keys.push_back(FilteredKey { serial: self.next_serial, keycode, pressed, since: now });
        self.next_serial += 1;
    }

    /// The input method is about to have given back a key: everything filtered before it is
    /// answered, but not the key itself, which [`Self::key_delivered`] is for.
    pub fn key_returned(&mut self, keycode: u32, pressed: bool) {
        let position =
            self.keys.iter().position(|key| key.keycode == keycode && key.pressed == pressed);
        match position {
            Some(position) => drop(self.keys.drain(..position)),
            // The press never was with the input method, so it came after all that is held.
            None if pressed => self.keys.clear(),
            None => (),
        }
    }

    /// The key of the last [`Self::key_returned`] has gone to the application.
    pub fn key_delivered(&mut self, keycode: u32, pressed: bool, now: Instant) {
        self.answered = Some(now);
        if self.keys.front().is_some_and(|key| key.keycode == keycode && key.pressed == pressed) {
            self.keys.pop_front();
        }
    }

    /// The input method has sent text, without telling for which key.
    ///
    /// With more than one key press on the way, it could be the answer to any of them.
    pub fn text_delivered(&mut self, now: Instant) {
        self.answered = Some(now);
        let mut presses = self.keys.iter().enumerate().filter(|(_, key)| key.pressed);
        if let (Some((position, _)), None) = (presses.next(), presses.next()) {
            self.keys.drain(..=position);
        }
    }

    /// Whether an event has to wait. One that `starts` waiting does so for a key press, all others
    /// only stay behind an event that is waiting already.
    pub fn must_hold(&self, starts: bool) -> bool {
        !self.held.is_empty() || (starts && self.keys.iter().any(|key| key.pressed))
    }

    pub fn hold(&mut self, event: T) {
        let last_press = self.keys.iter().rev().find(|key| key.pressed).map(|key| key.serial);
        let last_held = self.held.back().map(|(serial, _)| *serial);
        self.held.push_back((last_press.max(last_held).unwrap_or(0), event));
    }

    /// The next event whose key presses are all answered.
    pub fn pop_ready(&mut self) -> Option<T> {
        let (serial, _) = self.held.front()?;
        if self.keys.iter().any(|key| key.pressed && key.serial <= *serial) {
            return None;
        }
        self.held.pop_front().map(|(_, event)| event)
    }

    /// Whether the input context may be replaced now. The keys that the input method still has are
    /// lost with the old one. [`Self::switched`] has to follow once it is replaced.
    pub fn may_switch(&mut self, now: Instant) -> bool {
        let wanted = *self.switch_wanted.get_or_insert(now);
        if self.keys.iter().any(|key| key.pressed) && now < wanted + SWITCH_LIMIT {
            return false;
        }
        true
    }

    /// The input context is replaced, whether it had to wait or not, and with it went the keys if
    /// it was the one that had them.
    pub fn switched(&mut self, keys_lost: bool) {
        self.switch_wanted = None;
        if keys_lost {
            self.give_up();
        }
    }

    /// When to call [`Self::expire`] and, where it said no, [`Self::may_switch`].
    pub fn deadline(&self) -> Option<Instant> {
        let limit = self.key_limit(self.keys.iter().find(|key| key.pressed)?);
        match self.switch_wanted {
            Some(wanted) => Some(limit.min(wanted + SWITCH_LIMIT)),
            None => self.held.front().map(|_| limit),
        }
    }

    fn key_limit(&self, key: &FilteredKey) -> Instant {
        self.answered.map_or(key.since, |answered| answered.max(key.since)) + ANSWER_LIMIT
    }

    /// Give up on the keys that the input method had for too long.
    pub fn expire(&mut self, now: Instant) {
        while self.keys.front().is_some_and(|key| now >= self.key_limit(key)) {
            self.keys.pop_front();
        }
    }

    /// Give up on all keys.
    pub fn give_up(&mut self) {
        self.keys.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u32 = 38;
    const B: u32 = 56;

    fn typed(order: &mut ImeOrder<&'static str>, keycode: u32, now: Instant) {
        order.key_filtered(keycode, true, now);
        order.key_filtered(keycode, false, now);
    }

    fn returned(order: &mut ImeOrder<&'static str>, keycode: u32, pressed: bool) {
        order.key_returned(keycode, pressed);
        order.key_delivered(keycode, pressed, Instant::now());
    }

    #[test]
    fn click_waits_for_the_keys_before_it() {
        let mut order = ImeOrder::new();
        let now = Instant::now();
        assert!(!order.must_hold(true));
        typed(&mut order, A, now);
        typed(&mut order, B, now);
        assert!(!order.must_hold(false));
        assert!(order.must_hold(true));
        order.hold("click");
        assert!(order.must_hold(false));
        order.hold("release");

        returned(&mut order, A, true);
        returned(&mut order, A, false);
        assert_eq!(order.pop_ready(), None);

        // Not before the last key is with the application.
        order.key_returned(B, true);
        assert_eq!(order.pop_ready(), None);
        order.key_delivered(B, true, Instant::now());
        assert_eq!(order.pop_ready(), Some("click"));
        assert_eq!(order.pop_ready(), Some("release"));
        assert_eq!(order.pop_ready(), None);
        assert!(!order.must_hold(true));
    }

    #[test]
    fn click_goes_before_the_keys_after_it() {
        let mut order = ImeOrder::new();
        let now = Instant::now();
        typed(&mut order, A, now);
        order.hold("click");
        typed(&mut order, B, now);
        order.hold("second click");

        // The input method took the A without a word, and gives back the B.
        order.key_returned(B, true);
        assert_eq!(order.pop_ready(), Some("click"));
        assert_eq!(order.pop_ready(), None);
        order.key_delivered(B, true, Instant::now());
        assert_eq!(order.pop_ready(), Some("second click"));
    }

    #[test]
    fn text_answers_the_only_key() {
        let mut order = ImeOrder::new();
        let now = Instant::now();
        order.key_filtered(A, true, now);
        order.hold("click");
        order.text_delivered(now);
        assert_eq!(order.pop_ready(), Some("click"));

        order.key_filtered(A, true, now);
        order.key_filtered(B, true, now);
        order.hold("click");
        order.text_delivered(now);
        assert_eq!(order.pop_ready(), None);
        // The release of the last key tells that all is answered.
        order.key_filtered(B, false, now);
        returned(&mut order, B, false);
        assert_eq!(order.pop_ready(), Some("click"));
    }

    #[test]
    fn key_that_was_not_filtered_goes_after_the_click() {
        let mut order = ImeOrder::new();
        order.key_filtered(A, true, Instant::now());
        order.hold("click");
        // A release may go to the application at once, and says nothing.
        order.key_returned(B, false);
        assert_eq!(order.pop_ready(), None);
        order.key_returned(B, true);
        assert_eq!(order.pop_ready(), Some("click"));
    }

    #[test]
    fn new_input_context_waits_for_the_keys_but_not_forever() {
        let mut order = ImeOrder::new();
        let now = Instant::now();
        assert!(order.may_switch(now));
        order.switched(true);
        typed(&mut order, A, now);
        assert!(!order.may_switch(now));
        returned(&mut order, A, true);
        assert!(order.may_switch(now));
        order.switched(true);

        // Somebody who goes on typing puts it off only for a while.
        let mut late = now;
        assert!((0..100).any(|_| {
            typed(&mut order, A, late);
            if order.may_switch(late) {
                return true;
            }
            assert!(order.deadline().unwrap() <= now + SWITCH_LIMIT);
            late += Duration::from_millis(100);
            order.key_returned(A, true);
            order.key_delivered(A, true, late);
            false
        }));
        assert_eq!(late, now + SWITCH_LIMIT);
        order.hold("click");
        assert_eq!(order.pop_ready(), None);
        // The keys went with the old input context, so nothing waits for them.
        order.switched(true);
        assert_eq!(order.pop_ready(), Some("click"));
        assert_eq!(order.deadline(), None);
    }

    #[test]
    fn nothing_is_left_of_a_switch_without_the_focus() {
        let mut order = ImeOrder::new();
        let now = Instant::now();
        typed(&mut order, A, now);
        assert!(!order.may_switch(now));
        returned(&mut order, A, true);
        // The window has lost the focus by now, so nobody asks whether it may.
        order.switched(false);

        let later = now + SWITCH_LIMIT * 2;
        order.key_filtered(B, true, later);
        assert_eq!(order.deadline(), None);
        // The next one waits for its keys again.
        assert!(!order.may_switch(later));
        assert_eq!(order.deadline(), Some(later + ANSWER_LIMIT));
    }

    #[test]
    fn switch_of_another_window_keeps_the_keys() {
        let mut order = ImeOrder::new();
        order.key_filtered(A, true, Instant::now());
        order.hold("click");
        order.switched(false);
        assert_eq!(order.pop_ready(), None);
    }

    #[test]
    fn silent_input_method_holds_a_click_only_for_a_while() {
        let mut order = ImeOrder::new();
        let now = Instant::now();
        typed(&mut order, A, now);
        assert_eq!(order.deadline(), None);
        order.hold("click");
        let deadline = order.deadline().unwrap();
        order.expire(deadline - Duration::from_millis(1));
        assert_eq!(order.pop_ready(), None);
        order.expire(deadline);
        assert_eq!(order.pop_ready(), Some("click"));
        assert_eq!(order.deadline(), None);
    }

    #[test]
    fn slow_application_does_not_use_up_the_limit() {
        let mut order = ImeOrder::new();
        let mut now = Instant::now();
        for _ in 0..5 {
            order.key_filtered(A, true, now);
        }
        order.hold("click");
        for _ in 0..4 {
            now += Duration::from_millis(300);
            order.key_returned(A, true);
            order.key_delivered(A, true, now);
            order.expire(now + Duration::from_millis(100));
            assert_eq!(order.pop_ready(), None);
        }
        order.expire(order.deadline().unwrap());
        assert_eq!(order.pop_ready(), Some("click"));
    }
}
