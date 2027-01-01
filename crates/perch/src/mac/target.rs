//! What a button's click is sent to: an object that runs a closure.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::NSObject;

pub(crate) struct Ivars {
    pressed: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject may be subclassed, and `Target` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PerchTarget"]
    #[ivars = Ivars]
    pub(crate) struct Target;

    impl Target {
        #[unsafe(method(pressed:))]
        fn pressed(&self, _sender: Option<&AnyObject>) {
            (self.ivars().pressed)();
        }
    }
);

impl Target {
    pub fn action() -> Sel {
        sel!(pressed:)
    }

    pub fn new(mtm: MainThreadMarker, pressed: impl Fn() + 'static) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            pressed: Box::new(pressed),
        });
        // SAFETY: NSObject's initializer.
        unsafe { msg_send![super(this), init] }
    }
}
