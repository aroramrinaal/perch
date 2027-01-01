//! The item and its panel as one thing: a click on the item opens the panel under it and a second
//! one closes it, and the item looks pressed for as long as the panel is open.

use std::cell::RefCell;
use std::rc::Rc;

use super::main_thread::{Timer, after};
use super::panel::{Closed, FloatingPanel};
use super::status_item::{Button, Click, Part, StatusItem};
use crate::sink::Sink;

const PLACEMENT_RETRIES: u8 = 5;

struct Inner {
    item: StatusItem,
    panel: FloatingPanel,
    retry: RefCell<Option<Timer>>,
    stops: Sink<()>,
    seconds: Sink<Click>,
    toggles: Sink<bool>,
    closes: Sink<Closed>,
}

pub struct MenuBarApp {
    inner: Rc<Inner>,
}

impl MenuBarApp {
    pub fn new(item: StatusItem, panel: FloatingPanel) -> Self {
        let inner = Rc::new(Inner {
            item,
            panel,
            retry: RefCell::default(),
            stops: Sink::default(),
            seconds: Sink::default(),
            toggles: Sink::default(),
            closes: Sink::default(),
        });
        let weak = Rc::downgrade(&inner);
        inner.item.on_click(move |click| {
            let Some(inner) = weak.upgrade() else { return };
            match (click.button, click.part) {
                (Button::Right, _) => inner.seconds.emit(click),
                (Button::Left, Part::Stop) => inner.stops.emit(()),
                (Button::Left, Part::Body) if inner.panel.is_shown() => inner.panel.hide(),
                (Button::Left, Part::Body) => inner.open(PLACEMENT_RETRIES),
            }
        });
        let weak = Rc::downgrade(&inner);
        inner.panel.on_close(move |why: Closed| {
            if let Some(inner) = weak.upgrade() {
                inner.item.set_highlighted(false);
                inner.closes.emit(why);
                inner.toggles.emit(false);
            }
        });
        Self { inner }
    }

    pub fn item(&self) -> &StatusItem {
        &self.inner.item
    }

    pub fn panel(&self) -> &FloatingPanel {
        &self.inner.panel
    }

    /// Waits up to half a second for AppKit to place the item on a display.
    /// Calling `close` cancels a pending open.
    pub fn open(&self) {
        self.inner.open(PLACEMENT_RETRIES);
    }

    pub fn close(&self) {
        self.inner.retry.borrow_mut().take();
        self.inner.panel.hide();
    }

    pub fn is_open(&self) -> bool {
        self.inner.panel.is_shown()
    }

    /// A click on the square of a look that has one.
    pub fn on_stop(&self, stop: impl FnMut(()) + 'static) {
        self.inner.stops.set(stop);
    }

    /// A right click, or a click with Control held.
    pub fn on_secondary(&self, clicked: impl FnMut(Click) + 'static) {
        self.inner.seconds.set(clicked);
    }

    /// The panel went away, and why.
    pub fn on_close(&self, closed: impl FnMut(Closed) + 'static) {
        self.inner.closes.set(closed);
    }

    /// The panel opened (`true`) or went away.
    pub fn on_toggle(&self, toggled: impl FnMut(bool) + 'static) {
        self.inner.toggles.set(toggled);
    }
}

impl Inner {
    fn open(self: &Rc<Self>, retries: u8) {
        self.retry.borrow_mut().take();
        self.panel.spare_window(self.item.window_number());
        if self
            .item
            .rect()
            .is_some_and(|item| self.panel.try_show_under(item))
        {
            self.item.set_highlighted(true);
            self.toggles.emit(true);
        } else if retries > 0 && !self.panel.is_shown() {
            // Give AppKit a moment to place the button at launch or after a display change.
            let weak = Rc::downgrade(self);
            *self.retry.borrow_mut() = Some(after(0.1, move || {
                if let Some(inner) = weak.upgrade() {
                    inner.open(retries - 1);
                }
            }));
        }
    }
}
