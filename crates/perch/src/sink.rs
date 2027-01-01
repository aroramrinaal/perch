//! Where an app's callback is kept. AppKit calls back in the middle of other calls, so what comes
//! in while the callback runs waits its turn instead of running inside it.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

type Callback<T> = Box<dyn FnMut(T)>;

pub(crate) struct Sink<T> {
    callback: RefCell<Option<Callback<T>>>,
    waiting: RefCell<VecDeque<T>>,
    busy: Cell<bool>,
}

impl<T> Default for Sink<T> {
    fn default() -> Self {
        Self {
            callback: RefCell::new(None),
            waiting: RefCell::new(VecDeque::new()),
            busy: Cell::new(false),
        }
    }
}

impl<T> Sink<T> {
    pub fn set(&self, callback: impl FnMut(T) + 'static) {
        *self.callback.borrow_mut() = Some(Box::new(callback));
    }

    pub fn emit(&self, value: T) {
        self.waiting.borrow_mut().push_back(value);
        if self.busy.replace(true) {
            return;
        }
        loop {
            let Some(value) = self.waiting.borrow_mut().pop_front() else {
                break;
            };
            let Some(mut callback) = self.callback.borrow_mut().take() else {
                continue;
            };
            callback(value);
            // The callback may have set another in its place.
            let mut slot = self.callback.borrow_mut();
            if slot.is_none() {
                *slot = Some(callback);
            }
        }
        self.busy.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn what_comes_in_during_a_call_runs_after_it() {
        let sink = Rc::new(Sink::<u32>::default());
        let seen = Rc::new(RefCell::new(Vec::new()));
        let (again, log) = (Rc::clone(&sink), Rc::clone(&seen));
        sink.set(move |n| {
            log.borrow_mut().push(format!("in {n}"));
            if n == 1 {
                again.emit(2);
            }
            log.borrow_mut().push(format!("out {n}"));
        });
        sink.emit(1);
        assert_eq!(*seen.borrow(), ["in 1", "out 1", "in 2", "out 2"]);
    }
}
