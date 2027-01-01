//! A pace run against the clock: hand it the app's mood whenever that may have changed, and it
//! calls back with each mood the item should show, when it should.

use std::cell::RefCell;
use std::rc::Rc;

use super::main_thread::{self, Timer};
use crate::pace::{self, Mood, Pace};
use crate::sink::Sink;

struct Inner<M: Mood> {
    pace: RefCell<Pace<M>>,
    waiting: RefCell<Option<Timer>>,
    shows: Sink<M>,
}

/// Main thread only.
pub struct Pacer<M: Mood + 'static> {
    inner: Rc<Inner<M>>,
}

impl<M: Mood + 'static> Pacer<M> {
    /// `show` is called with every mood as its time comes. The item starts at rest.
    pub fn new(show: impl FnMut(M) + 'static) -> Self {
        let inner = Rc::new(Inner {
            pace: RefCell::new(Pace::default()),
            waiting: RefCell::new(None),
            shows: Sink::default(),
        });
        inner.shows.set(show);
        Self { inner }
    }

    /// The app is in mood `now`. `end` is how a task ended, said once, when it does.
    pub fn take(&self, now: M, end: Option<M>) {
        let turn = self.inner.pace.borrow_mut().take(now, end);
        Inner::run(&self.inner, turn);
    }

    pub fn shown(&self) -> M {
        self.inner.pace.borrow().shown().clone()
    }
}

impl<M: Mood + 'static> Inner<M> {
    fn run(this: &Rc<Self>, turn: pace::Turn<M>) {
        match turn.timer {
            pace::Timer::Keep => {}
            pace::Timer::Stop => drop(this.waiting.borrow_mut().take()),
            pace::Timer::Start(seconds, _) => {
                let weak = Rc::downgrade(this);
                let timer = main_thread::after(seconds, move || {
                    if let Some(inner) = weak.upgrade() {
                        let turn = inner.pace.borrow_mut().fire();
                        Self::run(&inner, turn);
                    }
                });
                *this.waiting.borrow_mut() = Some(timer);
            }
        }
        if let Some(mood) = turn.show {
            this.shows.emit(mood);
        }
    }
}
