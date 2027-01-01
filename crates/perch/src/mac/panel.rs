//! A panel that hangs under the menu bar item: a window with no frame that takes the keys without
//! taking the app to the front, and that goes away at a click outside it, at Escape, and when
//! another window is turned to.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAutoresizingMaskOptions,
    NSBackingStoreType, NSColor, NSEvent, NSEventMask, NSEventType, NSGlassEffectView, NSPanel,
    NSPopUpMenuWindowLevel, NSResponder, NSScreen, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::surface::Surface;
use super::target::Target;
use crate::geometry::Rect;
use crate::input::Input;
use crate::sink::Sink;
use crate::{Error, place};

const ESCAPE: u16 = 53;

/// What lies behind the panel's content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// Liquid Glass, where macOS has it, and the popover's blur where it doesn't.
    Glass,
    /// The blur behind a system popover.
    Popover,
    /// The darker blur of a heads-up window.
    Hud,
    /// Nothing: whatever draws in the panel draws all of it.
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelStyle {
    /// In points.
    pub size: (f64, f64),
    pub material: Material,
    pub corner_radius: f64,
    /// Kept between the item and the panel.
    pub gap: f64,
    /// Kept between the panel and the edges of the screen.
    pub margin: f64,
    /// The panel takes the keys while it is open, so text can be typed in it.
    pub takes_keys: bool,
    /// Seconds the panel takes to come and to go.
    pub fade: f64,
}

impl Default for PanelStyle {
    fn default() -> Self {
        Self {
            size: (340.0, 420.0),
            material: Material::Glass,
            corner_radius: 18.0,
            gap: 6.0,
            margin: 8.0,
            takes_keys: true,
            fade: 0.12,
        }
    }
}

/// Why a panel went away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// The app asked.
    Asked,
    ClickOutside,
    Escape,
    /// Another window took the keys.
    LostKeys,
}

pub(crate) struct WindowIvars {
    takes_keys: Cell<bool>,
    lost_keys: RefCell<Option<Box<dyn Fn()>>>,
}

define_class!(
    // SAFETY: NSPanel may be subclassed, and `Window` has no `Drop`.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "PerchPanel"]
    #[ivars = WindowIvars]
    pub(crate) struct Window;

    impl Window {
        // A window without a title bar refuses the keys unless it says otherwise.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            self.ivars().takes_keys.get()
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key(&self) {
            // SAFETY: NSWindow has this method and takes nothing.
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            if let Some(lost) = &*self.ivars().lost_keys.borrow() {
                lost();
            }
        }
    }
);

struct Inner {
    mtm: MainThreadMarker,
    window: Retained<Window>,
    surface: Surface,
    style: Cell<PanelStyle>,
    shown: Cell<bool>,
    /// Counts every show and hide, so a fade that ends late knows it is out of date.
    turn: Cell<u64>,
    monitors: RefCell<Vec<Retained<AnyObject>>>,
    closes: Sink<Closed>,
    /// A window whose clicks are not clicks outside: the menu bar item's own.
    spared: Cell<Option<isize>>,
    dismiss: RefCell<Option<Retained<Target>>>,
}

/// Lives on the main thread. Dropping it closes it.
pub struct FloatingPanel {
    inner: Rc<Inner>,
}

impl FloatingPanel {
    pub fn new(style: PanelStyle) -> Result<Self, Error> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let frame = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(style.size.0, style.size.1),
        );
        let window = Window::alloc(mtm).set_ivars(WindowIvars {
            takes_keys: Cell::new(style.takes_keys),
            lost_keys: RefCell::new(None),
        });
        // SAFETY: NSWindow's designated initializer, with a style a panel may have.
        let window: Retained<Window> = unsafe {
            msg_send![
                super(window),
                initWithContentRect: frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        // SAFETY: the panel is held by this struct, not by AppKit.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setLevel(NSPopUpMenuWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        // Glass casts a shadow of its own, and the window's would be a square round it.
        let glass =
            style.material == Material::Glass && AnyClass::get(c"NSGlassEffectView").is_some();
        window.setHasShadow(!glass);
        window.setHidesOnDeactivate(false);
        window.setMovable(false);
        window.setFloatingPanel(true);
        window.setBecomesKeyOnlyIfNeeded(false);
        window.setWorksWhenModal(true);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);

        let surface = Surface::new(mtm, frame).ok_or(Error::NoMetal)?;
        let fills = NSAutoresizingMaskOptions::ViewWidthSizable
            | NSAutoresizingMaskOptions::ViewHeightSizable;
        surface.view().setAutoresizingMask(fills);
        let back = backing(mtm, &style, frame, surface.view());
        back.setAutoresizingMask(fills);
        window.setContentView(Some(&back));

        let inner = Rc::new(Inner {
            mtm,
            window,
            surface,
            style: Cell::new(style),
            shown: Cell::new(false),
            turn: Cell::new(0),
            monitors: RefCell::new(Vec::new()),
            closes: Sink::default(),
            spared: Cell::new(None),
            dismiss: RefCell::default(),
        });
        let weak = Rc::downgrade(&inner);
        *inner.window.ivars().lost_keys.borrow_mut() = Some(Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.hide(Closed::LostKeys);
            }
        }));
        Ok(Self { inner })
    }

    /// Add a native close control over the top-left of a clear panel. Reserve
    /// 24 points in that corner. The callback decides what to dismiss.
    /// Returns false if already installed or unavailable.
    pub fn add_dismiss_button(&self, label: &str, pressed: impl Fn() + 'static) -> bool {
        self.install_dismiss_button(label, pressed, false)
    }

    /// Like `add_dismiss_button`, but show the control only while the pointer is over the panel.
    pub fn add_hover_dismiss_button(&self, label: &str, pressed: impl Fn() + 'static) -> bool {
        self.install_dismiss_button(label, pressed, true)
    }

    fn install_dismiss_button(
        &self,
        label: &str,
        pressed: impl Fn() + 'static,
        hover: bool,
    ) -> bool {
        use objc2_app_kit::{
            NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSButton, NSImage,
        };
        use objc2_foundation::NSString;
        let inner = &self.inner;
        if inner.dismiss.borrow().is_some() || inner.style.get().material != Material::Clear {
            return false;
        }
        let Some(root) = inner.window.contentView() else {
            return false;
        };
        let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str("xmark"),
            Some(&NSString::from_str(label)),
        ) else {
            return false;
        };
        let target = Target::new(inner.mtm, pressed);
        // SAFETY: Target implements pressed: and is retained until the panel is dropped.
        let button = unsafe {
            NSButton::buttonWithImage_target_action(
                &image,
                Some(&target),
                Some(Target::action()),
                inner.mtm,
            )
        };
        button.setBordered(false);
        let symbol =
            objc2_app_kit::NSImageSymbolConfiguration::configurationWithPointSize_weight(9., 0.);
        button.setSymbolConfiguration(Some(&symbol));
        button.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(1., 0.78)));
        let side = 20.;
        let frame = NSRect::new(
            NSPoint::new(2., root.bounds().size.height - side - 2.),
            NSSize::new(side, side),
        );
        button.setFrame(NSRect::new(NSPoint::new(0., 0.), frame.size));
        let view: Retained<NSView> = if AnyClass::get(c"NSGlassEffectView").is_some() {
            let glass =
                NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(inner.mtm), frame);
            glass.setCornerRadius(side / 2.);
            glass.setContentView(Some(&button));
            Retained::into_super(glass)
        } else {
            let blur =
                NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(inner.mtm), frame);
            blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
            blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            blur.setState(NSVisualEffectState::Active);
            round(&blur, side / 2.);
            blur.addSubview(&button);
            Retained::into_super(blur)
        };
        // SAFETY: AppKit's constant is valid for the lifetime of the process.
        let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
        view.setAppearance(dark.as_deref());
        view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        root.addSubview(&view);
        if hover {
            inner.surface.reveal_on_hover(view);
        }
        *inner.dismiss.borrow_mut() = Some(target);
        true
    }

    /// What draws in the panel draws into this.
    pub fn surface(&self) -> &Surface {
        &self.inner.surface
    }

    /// Opens the panel under `anchor`, a place on the screen such as the menu bar item's.
    /// Leaves the panel alone if no display contains the anchor’s center.
    pub fn show_under(&self, anchor: Rect) {
        self.try_show_under(anchor);
    }

    pub(super) fn try_show_under(&self, anchor: Rect) -> bool {
        let Some(screen) = screen_at(self.inner.mtm, anchor) else {
            return false;
        };
        Inner::show(&self.inner, anchor, screen);
        true
    }

    pub fn hide(&self) {
        self.inner.hide(Closed::Asked);
    }

    pub fn is_shown(&self) -> bool {
        self.inner.shown.get()
    }

    /// Called whenever the panel goes away, whatever made it.
    pub fn on_close(&self, closed: impl FnMut(Closed) + 'static) {
        self.inner.closes.set(closed);
    }

    /// A click in the window of this number is not a click outside. The menu bar item's window
    /// goes here, so a click on the item can close the panel itself instead of closing and
    /// opening it in one go.
    pub fn spare_window(&self, number: Option<isize>) {
        self.inner.spared.set(number);
    }

    /// In points. An open panel keeps its top edge where it is.
    pub fn set_size(&self, width: f64, height: f64) {
        let mut style = self.inner.style.get();
        style.size = (width, height);
        self.inner.style.set(style);
        let frame = self.inner.window.frame();
        let top = frame.origin.y + frame.size.height;
        let to = NSRect::new(
            NSPoint::new(frame.origin.x, top - height),
            NSSize::new(width, height),
        );
        self.inner.window.setFrame_display(to, true);
        self.inner.window.invalidateShadow();
    }

    /// The number macOS knows the panel's window by.
    pub fn window_number(&self) -> isize {
        self.inner.window.windowNumber()
    }

    /// Where the panel is on the screen.
    pub fn rect(&self) -> Rect {
        let frame = self.inner.window.frame();
        Rect::new(
            frame.origin.x,
            frame.origin.y,
            frame.size.width,
            frame.size.height,
        )
    }
}

impl Drop for FloatingPanel {
    fn drop(&mut self) {
        self.inner.unwatch();
        self.inner.surface.close();
        self.inner.window.ivars().lost_keys.borrow_mut().take();
        self.inner.window.orderOut(None);
    }
}

impl Inner {
    fn show(this: &Rc<Self>, anchor: Rect, screen: Rect) {
        let style = this.style.get();
        let at = place::under(anchor, style.size, screen, style.gap, style.margin);
        let frame = NSRect::new(NSPoint::new(at.x, at.y), NSSize::new(at.w, at.h));
        this.turn.set(this.turn.get() + 1);
        let window = &this.window;
        let was_shown = this.shown.replace(true);
        window.setFrame_display(frame, true);
        if !was_shown {
            window.setAlphaValue(0.0);
        }
        window.orderFrontRegardless();
        if style.takes_keys {
            window.makeKeyWindow();
            let view: &NSResponder = this.surface.view();
            window.makeFirstResponder(Some(view));
        }
        window.invalidateShadow();
        fade(window, 1.0, style.fade, None);
        if !was_shown {
            Self::watch(this);
            this.surface.send(Input::Shown);
        }
    }

    fn hide(&self, why: Closed) {
        if !self.shown.replace(false) {
            return;
        }
        self.unwatch();
        self.surface.set_animating(false);
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        let window = self.window.clone();
        let fade_time = self.style.get().fade;
        let done = RcBlock::new(move || {
            // A panel opened again meanwhile stays.
            if window.alphaValue() <= 0.01 {
                window.orderOut(None);
            }
        });
        fade(&self.window, 0.0, fade_time, Some(&done));
        self.surface.send(Input::Hidden);
        self.closes.emit(why);
    }

    /// Watches for what closes a panel, for as long as it is open and no longer.
    fn watch(this: &Rc<Self>) {
        let downs =
            NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        let mut monitors = this.monitors.borrow_mut();

        // Clicks in other apps, and on the desktop and the menu bar.
        let weak = Rc::downgrade(this);
        let outside = RcBlock::new(move |_event: NonNull<NSEvent>| {
            if let Some(inner) = weak.upgrade() {
                inner.hide(Closed::ClickOutside);
            }
        });
        monitors.extend(NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
            downs, &outside,
        ));

        // Clicks in this app's other windows, and Escape.
        let weak = Rc::downgrade(this);
        let inside = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            let Some(inner) = weak.upgrade() else {
                return event.as_ptr();
            };
            // SAFETY: AppKit hands a live event to its monitors.
            let seen = unsafe { event.as_ref() };
            let window = seen.windowNumber();
            if seen.r#type() == NSEventType::KeyDown {
                if seen.keyCode() == ESCAPE && inner.window.isKeyWindow() {
                    inner.hide(Closed::Escape);
                    return std::ptr::null_mut();
                }
            } else if window != inner.window.windowNumber() && Some(window) != inner.spared.get() {
                inner.hide(Closed::ClickOutside);
            }
            event.as_ptr()
        });
        // SAFETY: the block returns the event it was given, or none to swallow it.
        monitors.extend(unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                downs | NSEventMask::KeyDown,
                &inside,
            )
        });
    }

    fn unwatch(&self) {
        for monitor in self.monitors.borrow_mut().drain(..) {
            // SAFETY: each was handed out by `addMonitor` and is removed once.
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
    }
}

/// Eases the window's opacity to `alpha`.
fn fade(window: &Window, alpha: f64, seconds: f64, done: Option<&block2::DynBlock<dyn Fn()>>) {
    if seconds <= 0.0 {
        window.setAlphaValue(alpha);
        if let Some(done) = done {
            done.call(());
        }
        return;
    }
    let change = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit hands a live context to the block.
        unsafe { context.as_ref() }.setDuration(seconds);
        window.animator().setAlphaValue(alpha);
    });
    NSAnimationContext::runAnimationGroup_completionHandler(&change, done);
}

/// What of the display under `anchor` is free of the menu bar and the Dock.
fn screen_at(mtm: MainThreadMarker, anchor: Rect) -> Option<Rect> {
    let screens = NSScreen::screens(mtm);
    let screen = screens.iter().find(|screen| {
        let frame = screen.frame();
        place::on_display(
            anchor,
            Rect::new(
                frame.origin.x,
                frame.origin.y,
                frame.size.width,
                frame.size.height,
            ),
        )
    })?;
    let free = screen.visibleFrame();
    Some(Rect::new(
        free.origin.x,
        free.origin.y,
        free.size.width,
        free.size.height,
    ))
}

/// The view behind the surface: the material, cut to the panel's corners.
fn backing(
    mtm: MainThreadMarker,
    style: &PanelStyle,
    frame: NSRect,
    surface: &NSView,
) -> Retained<NSView> {
    let radius = style.corner_radius;
    let has_glass = AnyClass::get(c"NSGlassEffectView").is_some();
    match style.material {
        Material::Glass if has_glass => {
            let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), frame);
            glass.setCornerRadius(radius);
            glass.setContentView(Some(surface));
            Retained::into_super(glass)
        }
        Material::Clear => {
            let plain = NSView::initWithFrame(NSView::alloc(mtm), frame);
            round(&plain, radius);
            plain.addSubview(surface);
            plain
        }
        material => {
            let blur = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
            blur.setMaterial(if material == Material::Hud {
                NSVisualEffectMaterial::HUDWindow
            } else {
                NSVisualEffectMaterial::Popover
            });
            blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            blur.setState(NSVisualEffectState::Active);
            round(&blur, radius);
            blur.addSubview(surface);
            Retained::into_super(blur)
        }
    }
}

fn round(view: &NSView, radius: f64) {
    view.setWantsLayer(true);
    if let Some(layer) = view.layer() {
        layer.setCornerRadius(radius);
        layer.setMasksToBounds(true);
        // SAFETY: Core Animation's own constant.
        layer.setCornerCurve(unsafe { objc2_quartz_core::kCACornerCurveContinuous });
    }
}
