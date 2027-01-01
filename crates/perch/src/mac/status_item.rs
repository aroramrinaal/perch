//! The living item in the menu bar: a mark that is alone at rest, and that grows into a pill with
//! a word beside it while something goes on.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAccessibility, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSApplication, NSAutoresizingMaskOptions, NSEvent, NSEventMask, NSEventModifierFlags,
    NSEventType, NSFont, NSStatusBar, NSStatusBarButton, NSStatusItem, NSView,
    NSWindowOcclusionState, NSWorkspace,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString};

use super::icon_view::IconView;
use super::layers::Layers;
use super::main_thread::{self, Timer};
use super::target::Target;
use super::words;
use crate::Error;
use crate::geometry::Rect;
use crate::layout::{self, Frames, STOP_ROOM};
use crate::look::{Aside, Look, Style};
use crate::sink::Sink;

/// What of the item a click fell on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Body,
    /// The square at the end of a look that has one.
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    /// The right button, or the left with Control held.
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    pub part: Part,
    pub button: Button,
    /// Where the item is on the screen, for what opens under it.
    pub item: Rect,
}

struct Shown {
    /// What the app asked for, and what is drawn: the same, unless there is no room for words.
    asked: Look,
    look: Look,
    frames: Frames,
    /// The words last measured, and how wide they were.
    measured: (String, f64),
    dark: bool,
}

struct Inner {
    mtm: MainThreadMarker,
    item: Retained<NSStatusItem>,
    button: Retained<NSStatusBarButton>,
    view: Retained<IconView>,
    font: Retained<NSFont>,
    style: Style,
    layers: RefCell<Layers>,
    shown: RefCell<Option<Shown>>,
    later: RefCell<Option<Timer>>,
    clicks: Sink<Click>,
    _target: RefCell<Option<Retained<Target>>>,
    highlighted: Cell<bool>,
    /// macOS left the item out for want of room, so it does without words until it rests again.
    tight: Cell<bool>,
    fits: RefCell<Option<Timer>>,
}

/// Lives on the main thread, and leaves the menu bar when it is dropped.
pub struct StatusItem {
    inner: Rc<Inner>,
}

impl StatusItem {
    /// Puts an item in the menu bar that shows `look`. Main thread only, and only once the app
    /// has an `NSApplication`.
    pub fn new(style: Style, look: Look) -> Result<Self, Error> {
        Self::make(style, look, false)
    }

    /// A solid black capsule with light text on any wallpaper.
    pub fn black_pill(style: Style, look: Look) -> Result<Self, Error> {
        Self::make(style, look, true)
    }

    fn make(style: Style, look: Look, black: bool) -> Result<Self, Error> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(28.0);
        let button = item.button(mtm).ok_or(Error::NoButton)?;
        let font = words::font(style.font_size);
        let layers = Layers::new(&style, &font, black);

        let view = IconView::new(mtm, button.bounds());
        view.setLayer(Some(&layers.root));
        view.setWantsLayer(true);
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        button.addSubview(&view);

        let inner = Rc::new(Inner {
            mtm,
            item,
            button,
            view,
            font,
            style,
            layers: RefCell::new(layers),
            shown: RefCell::new(None),
            later: RefCell::new(None),
            clicks: Sink::default(),
            _target: RefCell::new(None),
            highlighted: Cell::new(false),
            tight: Cell::new(false),
            fits: RefCell::new(None),
        });

        let weak = Rc::downgrade(&inner);
        let target = Target::new(mtm, move || {
            if let Some(inner) = weak.upgrade() {
                inner.pressed();
            }
        });
        // SAFETY: the target answers `pressed:`, and is kept for as long as the button is.
        unsafe {
            let object: &AnyObject = &target;
            inner.button.setTarget(Some(object));
            inner.button.setAction(Some(Target::action()));
        }
        inner
            .button
            .sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown);
        *inner._target.borrow_mut() = Some(target);

        let weak = Rc::downgrade(&inner);
        inner.view.on_change(move || {
            if let Some(inner) = weak.upgrade() {
                inner.changed();
            }
        });
        inner.item.setVisible(true);
        Inner::show(&inner, look);
        Ok(Self { inner })
    }

    /// Shows `look` now. Whatever was to be shown later is forgotten.
    pub fn show(&self, look: Look) {
        self.inner.later.borrow_mut().take();
        Inner::show(&self.inner, look);
    }

    /// Shows `look` in `seconds`, unless another is shown or asked for first. This is what keeps
    /// an item from flickering: a state that is over in a moment never shows at all.
    pub fn show_in(&self, seconds: f64, look: Look) {
        let weak = Rc::downgrade(&self.inner);
        let look = RefCell::new(Some(look));
        let timer = main_thread::after(seconds, move || {
            if let (Some(inner), Some(look)) = (weak.upgrade(), look.borrow_mut().take()) {
                inner.later.borrow_mut().take();
                Inner::show(&inner, look);
            }
        });
        *self.inner.later.borrow_mut() = Some(timer);
    }

    /// Whether a look waits to be shown.
    pub fn has_later(&self) -> bool {
        self.inner.later.borrow().is_some()
    }

    /// Called on the main thread for every click on the item.
    pub fn on_click(&self, clicked: impl FnMut(Click) + 'static) {
        self.inner.clicks.set(clicked);
    }

    /// Where the item is on the screen, while it is in a menu bar.
    pub fn rect(&self) -> Option<Rect> {
        self.inner.rect()
    }

    /// Holds the pressed look, for as long as something is open under the item.
    pub fn set_highlighted(&self, on: bool) {
        // The black capsule already supplies its own background.
        if self.inner.layers.borrow().black {
            return;
        }
        self.inner.highlighted.set(on);
        self.inner.button.highlight(on);
    }

    /// False when macOS has left the item out for want of room, as beside a notch.
    pub fn is_seen(&self) -> bool {
        self.inner.is_seen()
    }

    pub fn set_visible(&self, visible: bool) {
        self.inner.item.setVisible(visible);
    }

    /// The number AppKit knows the item's own window by. A panel under the item is told it, so a
    /// click on the item is not taken for a click outside.
    pub fn window_number(&self) -> Option<isize> {
        self.inner
            .button
            .window()
            .map(|window| window.windowNumber())
    }
}

impl Drop for StatusItem {
    fn drop(&mut self) {
        self.inner.later.borrow_mut().take();
        self.inner.fits.borrow_mut().take();
        NSStatusBar::systemStatusBar().removeStatusItem(&self.inner.item);
    }
}

impl Inner {
    fn show(this: &Rc<Self>, asked: Look) {
        let asked = if this.layers.borrow().black {
            asked.pill()
        } else {
            asked
        };
        if !asked.pill {
            this.tight.set(false);
        }
        let was_seen = this.is_seen();
        if !this.draw(asked.clone()) {
            return;
        }
        // macOS leaves out an item that has no room. Then it does without words.
        if was_seen && asked.pill && !this.tight.get() {
            let weak = Rc::downgrade(this);
            let check = main_thread::after(0.4, move || {
                let Some(inner) = weak.upgrade() else { return };
                let asked = inner
                    .shown
                    .borrow()
                    .as_ref()
                    .map(|shown| shown.asked.clone());
                if let Some(asked) = asked
                    && asked.pill
                    && !inner.tight.get()
                    && !inner.is_seen()
                {
                    inner.tight.set(true);
                    inner.draw(asked);
                }
            });
            *this.fits.borrow_mut() = Some(check);
        }
    }

    /// False when `asked` is what shows already.
    fn draw(&self, asked: Look) -> bool {
        let look = if self.tight.get() {
            asked.clone().tight()
        } else {
            asked.clone()
        };
        let mut shown = self.shown.borrow_mut();
        let was = shown.as_ref();
        if was.is_some_and(|was| was.look == look && was.asked == asked) {
            return false;
        }
        let measured = match (&look.aside, was) {
            (Aside::Words(text), Some(was)) if *text == was.measured.0 => was.measured.clone(),
            (Aside::Words(text), _) => (text.clone(), words::width(text, &self.font)),
            _ => (String::new(), 0.0),
        };
        let least = match was {
            Some(was) if look.keep_width && was.look.keep_width && !self.tight.get() => {
                was.frames.width
            }
            _ => 0.0,
        };
        let frames = layout::frames(&look, &self.style, measured.1, least);
        let dark = self.is_dark();
        let bar_height = self.button.bounds().size.height;

        self.item.setLength(frames.width);
        self.view.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(frames.width, bar_height),
        ));
        let ease = if self.calm() { 0.0 } else { self.style.ease };
        let line = self.font.ascender() - self.font.descender() + self.font.leading();
        self.layers.borrow_mut().show(
            &look,
            was.map(|was| (&was.look, &was.frames)),
            &frames,
            &self.style,
            bar_height,
            dark,
            self.scale(),
            line,
            ease,
            self.pill_fill(),
        );
        if was.is_none_or(|was| was.look.words != look.words) {
            let words = (!look.words.is_empty()).then(|| NSString::from_str(&look.words));
            if !self.layers.borrow().black {
                self.button.setToolTip(words.as_deref());
            }
            self.button.setAccessibilityLabel(words.as_deref());
        }
        if self.highlighted.get() {
            self.button.highlight(true);
        }
        *shown = Some(Shown {
            asked,
            look,
            frames,
            measured,
            dark,
        });
        true
    }

    /// The bar turned light or dark, or the item is on another display now.
    fn changed(&self) {
        let Ok(mut shown) = self.shown.try_borrow_mut() else {
            return;
        };
        let Some(shown) = shown.as_mut() else { return };
        let dark = self.is_dark();
        let layers = self.layers.borrow();
        layers.rescale(self.scale());
        if dark != shown.dark {
            shown.dark = dark;
            layers.tint(&shown.look, self.pill_fill(), dark);
        }
    }

    fn pressed(&self) {
        let Some(item) = self.rect() else { return };
        let event = NSApplication::sharedApplication(self.mtm).currentEvent();
        let right = event.is_some_and(|event| {
            event.r#type() == NSEventType::RightMouseDown
                || event
                    .modifierFlags()
                    .contains(NSEventModifierFlags::Control)
        });
        let has_stop = self.shown.borrow().as_ref().is_some_and(|s| s.look.stop);
        // By where the pointer is: the click itself always says the left edge of the item.
        let at = NSEvent::mouseLocation();
        let on_stop = has_stop && !right && at.x >= item.right() - STOP_ROOM - 4.0;
        if self.highlighted.get() {
            self.button.highlight(true);
        }
        self.clicks.emit(Click {
            part: if on_stop { Part::Stop } else { Part::Body },
            button: if right { Button::Right } else { Button::Left },
            item,
        });
    }

    fn rect(&self) -> Option<Rect> {
        let window = self.button.window()?;
        let view: &NSView = &self.button;
        let rect = window.convertRectToScreen(view.convertRect_toView(view.bounds(), None));
        Some(Rect::new(
            rect.origin.x,
            rect.origin.y,
            rect.size.width,
            rect.size.height,
        ))
    }

    fn is_dark(&self) -> bool {
        // SAFETY: both names are AppKit's own constants.
        let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let names = NSArray::from_slice(&[light, dark]);
        let best = self
            .button
            .effectiveAppearance()
            .bestMatchFromAppearancesWithNames(&names);
        best.is_some_and(|name| *name == *dark)
    }

    fn scale(&self) -> f64 {
        self.button
            .window()
            .map_or(2.0, |window| window.backingScaleFactor())
    }

    fn is_seen(&self) -> bool {
        self.button.window().is_some_and(|window| {
            window
                .occlusionState()
                .contains(NSWindowOcclusionState::Visible)
        })
    }

    /// More of it for a user who asked for more contrast.
    fn pill_fill(&self) -> f32 {
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast() {
            self.style.pill_fill_contrast
        } else {
            self.style.pill_fill
        }
    }

    /// The user asked for less motion.
    fn calm(&self) -> bool {
        NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }
}
