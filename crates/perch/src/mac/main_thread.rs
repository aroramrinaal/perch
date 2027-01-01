//! Getting work onto the main thread, where AppKit lives, from any other.

use std::ffi::c_void;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::NSTimer;

unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

type Work = Box<dyn FnOnce() + Send>;

extern "C" fn run(context: *mut c_void) {
    // SAFETY: `post` made this pointer from a `Box<Work>` and hands it over exactly once.
    let work = unsafe { Box::from_raw(context.cast::<Work>()) };
    work();
}

/// Runs `work` on the main thread at its next turn. Callable from any thread.
pub fn post(work: impl FnOnce() + Send + 'static) {
    let work: Box<Work> = Box::new(Box::new(work));
    // SAFETY: the main queue lives as long as the process, and `run` takes the box back.
    unsafe {
        dispatch_async_f(&raw const _dispatch_main_q, Box::into_raw(work).cast(), run);
    }
}

/// A timer that is stopped when it is dropped.
pub struct Timer(Retained<NSTimer>);

impl Drop for Timer {
    fn drop(&mut self) {
        self.0.invalidate();
    }
}

/// Runs `work` once, `seconds` from now, unless the timer is dropped first. Main thread only.
pub fn after(seconds: f64, work: impl Fn() + 'static) -> Timer {
    let block = RcBlock::new(move |_| work());
    // SAFETY: the block takes the timer it is handed and keeps nothing of it.
    Timer(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) })
}
