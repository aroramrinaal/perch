//! The view inside the menu bar's button that holds the item's layers. Clicks go through it to
//! the button, and it says when the bar turns light or dark or moves to another display.

use std::cell::RefCell;
use std::ptr::null_mut;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect};

type Changed = Box<dyn Fn()>;

#[derive(Default)]
pub(crate) struct Ivars {
    changed: RefCell<Option<Changed>>,
}

define_class!(
    // SAFETY: NSView may be subclassed, and `IconView` has no `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "PerchIconView"]
    #[ivars = Ivars]
    pub(crate) struct IconView;

    impl IconView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            null_mut()
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: NSView has this method and takes nothing.
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.tell();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.tell();
        }
    }
);

impl IconView {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: NSView's designated initializer.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    pub fn on_change(&self, changed: impl Fn() + 'static) {
        *self.ivars().changed.borrow_mut() = Some(Box::new(changed));
    }

    fn tell(&self) {
        if let Some(changed) = &*self.ivars().changed.borrow() {
            changed();
        }
    }
}
