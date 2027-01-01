//! When an item changes, whatever the reason. It never flickers: a state that is over in a moment
//! does not show at all, and how a task ended stays for a moment before the item rests again.
//!
//! This is only the reckoning. [`Pacer`](crate::Pacer) runs it against the clock.

/// What an item can be doing, as far as pacing cares.
pub trait Mood: Clone + PartialEq {
    /// The mood of an item with nothing to say.
    fn rest() -> Self;
    /// Something goes on that a click could stop.
    fn can_stop(&self) -> bool;
    /// It waits for the user's answer.
    fn is_asking(&self) -> bool;
    /// How a task ended: shown for a moment, then the item rests.
    fn is_end(&self) -> bool;
    /// Seconds to wait before `to` takes the place of `from`. Nothing, for what shows at once.
    fn delay(from: &Self, to: &Self) -> f64;
}

/// Seconds an end stays.
pub const END_STAYS: f64 = 1.6;
/// Seconds before an end gives way to rest, when the app came to rest while it showed.
const REST_AFTER_END: f64 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub enum Timer<M> {
    /// Whatever was waited for still is.
    Keep,
    /// Nothing is waited for any more.
    Stop,
    /// Show this in so many seconds, in place of whatever was waited for.
    Start(f64, M),
}

/// What a step asks of whoever runs the pace.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn<M> {
    /// Show this now.
    pub show: Option<M>,
    pub timer: Timer<M>,
}

#[derive(Clone, Debug)]
pub struct Pace<M> {
    shown: M,
    next: Option<M>,
}

impl<M: Mood> Default for Pace<M> {
    fn default() -> Self {
        Self {
            shown: M::rest(),
            next: None,
        }
    }
}

impl<M: Mood> Pace<M> {
    pub fn shown(&self) -> &M {
        &self.shown
    }

    /// The app is in mood `now`. `end` is how a task ended, said once, when it does.
    pub fn take(&mut self, now: M, end: Option<M>) -> Turn<M> {
        let rest = M::rest();
        if now == rest {
            if let Some(end) = end
                && (self.shown.can_stop() || self.shown.is_asking())
            {
                return self.show(end);
            }
            if self.shown.is_end() {
                // A task that began meanwhile is over already.
                return if self.next.as_ref() == Some(&rest) {
                    keep()
                } else {
                    self.wait(REST_AFTER_END, rest)
                };
            }
        }
        if now == self.shown {
            self.next = None;
            return Turn {
                show: None,
                timer: Timer::Stop,
            };
        }
        if self.next.as_ref() == Some(&now) {
            return keep();
        }
        let delay = M::delay(&self.shown, &now);
        if delay > 0.0 {
            self.wait(delay, now)
        } else {
            self.show(now)
        }
    }

    /// The time waited for has come.
    pub fn fire(&mut self) -> Turn<M> {
        match self.next.take() {
            Some(mood) => self.show(mood),
            None => keep(),
        }
    }

    fn show(&mut self, mood: M) -> Turn<M> {
        self.next = None;
        if mood == self.shown {
            return Turn {
                show: None,
                timer: Timer::Stop,
            };
        }
        self.shown = mood.clone();
        let timer = if mood.is_end() {
            self.next = Some(M::rest());
            Timer::Start(END_STAYS, M::rest())
        } else {
            Timer::Stop
        };
        Turn {
            show: Some(mood),
            timer,
        }
    }

    fn wait(&mut self, seconds: f64, mood: M) -> Turn<M> {
        self.next = Some(mood.clone());
        Turn {
            show: None,
            timer: Timer::Start(seconds, mood),
        }
    }
}

fn keep<M>() -> Turn<M> {
    Turn {
        show: None,
        timer: Timer::Keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    enum Icon {
        Resting,
        Starting,
        Working(&'static str),
        Paused,
        Asking,
        Done,
    }
    use Icon::*;

    impl Mood for Icon {
        fn rest() -> Self {
            Resting
        }
        fn can_stop(&self) -> bool {
            matches!(self, Starting | Working(_) | Paused)
        }
        fn is_asking(&self) -> bool {
            *self == Asking
        }
        fn is_end(&self) -> bool {
            *self == Done
        }
        fn delay(from: &Self, to: &Self) -> f64 {
            match (from, to) {
                (Working(_), Working(_)) => 0.4,
                (Starting, Working(_)) => 0.0,
                (_, Paused) => 0.25,
                (_, Working(_) | Starting) => 0.3,
                _ => 0.0,
            }
        }
    }

    fn shows(turn: &Turn<Icon>) -> Option<Icon> {
        turn.show.clone()
    }

    #[test]
    fn a_task_that_is_over_in_a_moment_never_shows() {
        let mut pace = Pace::<Icon>::default();
        let began = pace.take(Working("Notes"), None);
        assert_eq!(began.timer, Timer::Start(0.3, Working("Notes")));
        assert_eq!(shows(&began), None);
        let over = pace.take(Resting, None);
        assert_eq!((shows(&over), over.timer), (None, Timer::Stop));
        assert_eq!(*pace.shown(), Resting);
    }

    #[test]
    fn work_shows_once_it_has_lasted() {
        let mut pace = Pace::<Icon>::default();
        pace.take(Working("Notes"), None);
        assert_eq!(shows(&pace.fire()), Some(Working("Notes")));
    }

    #[test]
    fn an_app_that_is_only_passed_through_is_not_named() {
        let mut pace = Pace::<Icon>::default();
        pace.take(Working("Notes"), None);
        pace.fire();
        assert_eq!(
            pace.take(Working("Finder"), None).timer,
            Timer::Start(0.4, Working("Finder"))
        );
        let back = pace.take(Working("Notes"), None);
        assert_eq!((shows(&back), back.timer), (None, Timer::Stop));
    }

    #[test]
    fn how_a_task_ended_stays_for_a_moment_then_the_item_rests() {
        let mut pace = Pace::<Icon>::default();
        pace.take(Starting, None);
        pace.fire();
        let ended = pace.take(Resting, Some(Done));
        assert_eq!(shows(&ended), Some(Done));
        assert_eq!(ended.timer, Timer::Start(END_STAYS, Resting));
        // Rest is said again while the end shows: nothing changes.
        assert_eq!(pace.take(Resting, None).timer, Timer::Keep);
        assert_eq!(shows(&pace.fire()), Some(Resting));
    }

    #[test]
    fn an_end_is_not_said_of_what_never_showed() {
        let mut pace = Pace::<Icon>::default();
        pace.take(Working("Notes"), None);
        let over = pace.take(Resting, Some(Done));
        assert_eq!(shows(&over), None);
    }

    #[test]
    fn a_pause_waits_a_little_and_work_after_starting_does_not() {
        let mut pace = Pace::<Icon>::default();
        pace.take(Starting, None);
        pace.fire();
        assert_eq!(
            shows(&pace.take(Working("Notes"), None)),
            Some(Working("Notes"))
        );
        assert_eq!(pace.take(Paused, None).timer, Timer::Start(0.25, Paused));
    }

    #[test]
    fn a_question_shows_at_once_and_its_answer_ends_it() {
        let mut pace = Pace::<Icon>::default();
        assert_eq!(shows(&pace.take(Asking, None)), Some(Asking));
        assert_eq!(shows(&pace.take(Resting, Some(Done))), Some(Done));
    }

    #[test]
    fn a_task_that_begins_while_an_end_shows_waits_its_turn() {
        let mut pace = Pace::<Icon>::default();
        pace.take(Starting, None);
        pace.fire();
        pace.take(Resting, Some(Done));
        assert_eq!(
            pace.take(Working("Notes"), None).timer,
            Timer::Start(0.3, Working("Notes"))
        );
        // It was over before it showed, so the end gives way to rest soon.
        assert_eq!(pace.take(Resting, None).timer, Timer::Start(0.6, Resting));
    }
}
