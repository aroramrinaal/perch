//! The part of a panel that something draws in: a view on a Metal layer, which hands on what the
//! pointer and the keys do and says when to draw. What draws is not this crate's business.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSEvent,
    NSEventModifierFlags, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{NSArray, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize};
use objc2_quartz_core::CALayer;

use super::main_thread;
use crate::input::{Input, Modifiers, PointerButton};
use crate::sink::Sink;

static NEXT: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// Every surface by its number, so a wake from another thread finds its own again.
    static SURFACES: RefCell<HashMap<u64, Weak<SurfaceView>>> = RefCell::new(HashMap::new());
}

pub(crate) struct Ivars {
    id: u64,
    metal: Retained<CALayer>,
    inputs: Sink<Input>,
    hover_view: RefCell<Option<Retained<NSView>>>,
    link: RefCell<Option<Retained<AnyObject>>>,
    animating: Cell<bool>,
    /// A frame was asked for and has not been drawn yet.
    woken: Arc<AtomicBool>,
}

define_class!(
    // SAFETY: NSView may be subclassed, and `SurfaceView` has no `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "PerchSurfaceView"]
    #[ivars = Ivars]
    pub(crate) struct SurfaceView;

    impl SurfaceView {
        #[unsafe(method(wantsUpdateLayer))]
        fn wants_update_layer(&self) -> bool {
            true
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: NSView has this method, and it takes a size.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.resized();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            // SAFETY: NSView has this method and takes nothing.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.resized();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.ivars().inputs.emit(Input::Appearance { dark: self.is_dark() });
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _link: Option<&AnyObject>) {
            self.frame();
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.moved(event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.moved(event);
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.moved(event);
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.moved(event);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.dispatch_input(Input::PointerLeft);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.pressed(event, PointerButton::Primary, true);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.pressed(event, PointerButton::Primary, false);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.pressed(event, PointerButton::Secondary, true);
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.pressed(event, PointerButton::Secondary, false);
        }

        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.pressed(event, PointerButton::Other, true);
        }

        #[unsafe(method(otherMouseUp:))]
        fn other_mouse_up(&self, event: &NSEvent) {
            self.pressed(event, PointerButton::Other, false);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let (x, y) = self.place(event);
            self.ivars().inputs.emit(Input::Scroll {
                x,
                y,
                dx: event.scrollingDeltaX(),
                dy: event.scrollingDeltaY(),
                precise: event.hasPreciseScrollingDeltas(),
            });
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.key(event, true);
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            self.key(event, false);
        }
    }
);

impl SurfaceView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Option<Retained<Self>> {
        // By name, so the crate needs no Metal bindings of its own.
        let class = AnyClass::get(c"CAMetalLayer")?;
        // SAFETY: CAMetalLayer is a CALayer, and `new` makes one.
        let metal: Retained<CALayer> = unsafe { msg_send![class, new] };
        metal.setOpaque(false);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let this = Self::alloc(mtm).set_ivars(Ivars {
            id,
            metal,
            inputs: Sink::default(),
            hover_view: RefCell::default(),
            link: RefCell::new(None),
            animating: Cell::new(false),
            woken: Arc::new(AtomicBool::new(false)),
        });
        // SAFETY: NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // The layer first, and then the wish for one: that makes the view host it as it is.
        this.setLayer(Some(&this.ivars().metal));
        this.setWantsLayer(true);

        let options = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the view owns the area and outlives it, and it takes no user info.
        let area = unsafe {
            let owner: &AnyObject = &this;
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                frame,
                options,
                Some(owner),
                None,
            )
        };
        this.addTrackingArea(&area);
        SURFACES.with_borrow_mut(|all| all.insert(id, Weak::from_retained(&this)));
        Some(this)
    }

    fn scale(&self) -> f64 {
        self.window()
            .map_or(2.0, |window| window.backingScaleFactor())
    }

    fn is_dark(&self) -> bool {
        // SAFETY: both names are AppKit's own constants.
        let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let names = NSArray::from_slice(&[light, dark]);
        let best = self
            .effectiveAppearance()
            .bestMatchFromAppearancesWithNames(&names);
        best.is_some_and(|name| *name == *dark)
    }

    fn resized(&self) {
        let size = self.bounds().size;
        let scale = self.scale();
        self.ivars().metal.setContentsScale(scale);
        self.ivars().inputs.emit(Input::Resized {
            width: size.width,
            height: size.height,
            scale,
        });
    }

    fn frame(&self) {
        self.ivars().woken.store(false, Ordering::Release);
        self.ivars().inputs.emit(Input::Frame);
    }

    fn place(&self, event: &NSEvent) -> (f64, f64) {
        let at = self.convertPoint_fromView(event.locationInWindow(), None);
        (at.x, at.y)
    }

    fn dispatch_input(&self, input: Input) {
        let hidden = match input {
            Input::PointerMoved { x, y } => {
                // Drag events can continue beyond the tracking area.
                let size = self.bounds().size;
                Some(x < 0. || y < 0. || x >= size.width || y >= size.height)
            }
            Input::PointerLeft | Input::Hidden => Some(true),
            _ => None,
        };
        if let Some(hidden) = hidden
            && let Some(view) = self.ivars().hover_view.borrow().as_ref()
            && view.isHidden() != hidden
        {
            view.setHidden(hidden);
        }
        self.ivars().inputs.emit(input);
    }

    fn moved(&self, event: &NSEvent) {
        let (x, y) = self.place(event);
        self.dispatch_input(Input::PointerMoved { x, y });
    }

    fn pressed(&self, event: &NSEvent, button: PointerButton, down: bool) {
        let (x, y) = self.place(event);
        self.ivars().inputs.emit(if down {
            let clicks = u32::try_from(event.clickCount()).unwrap_or(1);
            Input::PointerDown {
                x,
                y,
                button,
                clicks,
            }
        } else {
            Input::PointerUp { x, y, button }
        });
    }

    fn key(&self, event: &NSEvent, down: bool) {
        let flags = event.modifierFlags();
        self.ivars().inputs.emit(Input::Key {
            down,
            code: event.keyCode(),
            text: event
                .characters()
                .map(|text| text.to_string())
                .unwrap_or_default(),
            repeat: event.isARepeat(),
            modifiers: Modifiers {
                shift: flags.contains(NSEventModifierFlags::Shift),
                control: flags.contains(NSEventModifierFlags::Control),
                option: flags.contains(NSEventModifierFlags::Option),
                command: flags.contains(NSEventModifierFlags::Command),
            },
        });
    }

    /// Ticks with the display while `on`, and not at all otherwise.
    fn animate(&self, on: bool) {
        if self.ivars().animating.replace(on) == on {
            return;
        }
        let mut link = self.ivars().link.borrow_mut();
        if link.is_none() && on {
            // SAFETY: the view answers `tick:`, and the main run loop is there for good.
            unsafe {
                let made: Retained<AnyObject> =
                    msg_send![self, displayLinkWithTarget: self, selector: sel!(tick:)];
                let _: () = msg_send![&*made, addToRunLoop: &*NSRunLoop::mainRunLoop(), forMode: NSRunLoopCommonModes];
                *link = Some(made);
            }
        }
        if let Some(link) = &*link {
            // SAFETY: a display link can be paused.
            let _: () = unsafe { msg_send![&**link, setPaused: !on] };
        }
    }

    fn close(&self) {
        self.ivars().animating.set(false);
        if let Some(link) = self.ivars().link.borrow_mut().take() {
            // SAFETY: a display link can be stopped, which also lets go of the view.
            let _: () = unsafe { msg_send![&*link, invalidate] };
        }
        SURFACES.with_borrow_mut(|all| all.remove(&self.ivars().id));
    }
}

/// A handle on the surface. Cheap to clone; main thread only.
#[derive(Clone)]
pub struct Surface {
    view: Retained<SurfaceView>,
}

impl Surface {
    pub(crate) fn new(mtm: MainThreadMarker, frame: NSRect) -> Option<Self> {
        SurfaceView::new(mtm, frame).map(|view| Self { view })
    }

    pub(crate) fn view(&self) -> &NSView {
        &self.view
    }

    /// Hands `input` on as if it had happened: for tests, and for driving a panel from a script.
    pub fn send(&self, input: Input) {
        self.view.dispatch_input(input);
    }

    pub(super) fn reveal_on_hover(&self, view: Retained<NSView>) {
        view.setHidden(true);
        *self.view.ivars().hover_view.borrow_mut() = Some(view);
    }

    pub(crate) fn close(&self) {
        self.view.close();
    }

    /// The `CAMetalLayer *` to draw into. It lives as long as the panel does, and may only be
    /// touched on the main thread.
    pub fn metal_layer(&self) -> *mut c_void {
        Retained::as_ptr(&self.view.ivars().metal).cast_mut().cast()
    }

    /// In points.
    pub fn size(&self) -> (f64, f64) {
        let size = self.view.bounds().size;
        (size.width, size.height)
    }

    pub fn scale(&self) -> f64 {
        self.view.scale()
    }

    pub fn is_dark(&self) -> bool {
        self.view.is_dark()
    }

    /// Everything that happens to the surface is handed to `inputs`, on the main thread.
    pub fn on_input(&self, inputs: impl FnMut(Input) + 'static) {
        self.view.ivars().inputs.set(inputs);
    }

    /// While this is on, a [`Input::Frame`] comes with every refresh of the display. Turn it off
    /// as soon as nothing moves: a surface at rest costs nothing.
    pub fn set_animating(&self, on: bool) {
        self.view.animate(on);
    }

    /// Something to call from any thread when the surface should draw once more. However often
    /// it is called before that frame comes, one frame comes.
    pub fn waker(&self) -> impl Fn() + Send + Sync + 'static {
        let id = self.view.ivars().id;
        let woken = Arc::clone(&self.view.ivars().woken);
        move || {
            if woken.swap(true, Ordering::AcqRel) {
                return;
            }
            main_thread::post(move || {
                let view = SURFACES.with_borrow(|all| all.get(&id).and_then(Weak::load));
                if let Some(view) = view {
                    view.frame();
                }
            });
        }
    }
}
