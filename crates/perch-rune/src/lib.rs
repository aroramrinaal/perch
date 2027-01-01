//! Rune drawing inside a [`perch`] panel. The panel stays perch's: its window, its place under the
//! menu bar item, its material and the rules by which it goes away. What is in it is an ordinary
//! Rune app with a state of its own, drawn on the GPU straight into the panel's layer.
//!
//! Nothing is drawn while nothing changes. A frame comes when Rune asks for one, when something
//! is done to the panel, and with every refresh of the display for as long as something moves.

#![cfg(target_os = "macos")]

mod keys;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use perch::{Input, PointerButton, Surface, Timer};
use rune::embed::LayerHost;
use rune::{App, Tx};

/// After this many frames in a row that did not come, they are asked for this seldom, in seconds.
const MISSES: u32 = 8;
const RETRY: f64 = 0.25;

struct Shared<S: 'static> {
    // Before the surface: Rune lets go of the layer before the layer itself may go.
    host: RefCell<LayerHost<S>>,
    surface: Surface,
    /// Rune asked to be woken at a time of its own, for a timer or a delayed reveal.
    alarm: RefCell<Option<Timer>>,
    visible: Cell<bool>,
    drawn: Cell<u64>,
    /// Frames in a row that were wanted and did not come.
    misses: Cell<u32>,
}

/// A Rune app in a panel. Main thread only; dropping it takes Rune out of the panel.
pub struct RunePanel<S: 'static> {
    shared: Rc<Shared<S>>,
}

impl<S: 'static> RunePanel<S> {
    /// Starts `app` in `surface`, which is a panel's. The app's background should be left clear
    /// wherever the panel's material is to show through.
    pub fn attach(surface: &Surface, app: App<S>) -> Result<Self, String> {
        let (width, height) = surface.size();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(surface.waker());
        // SAFETY: the layer is a CAMetalLayer that the surface keeps alive, `Shared` drops the
        // host before the surface, and this is the main thread, where the layer is used.
        let host = unsafe {
            LayerHost::from_core_animation_layer_app(
                surface.metal_layer(),
                app.transparent(true),
                (width as f32, height as f32),
                surface.scale() as f32,
                surface.is_dark(),
                wake,
            )
        }
        .map_err(|error| format!("{error:?}"))?;
        let shared = Rc::new(Shared {
            host: RefCell::new(host),
            surface: surface.clone(),
            alarm: RefCell::new(None),
            visible: Cell::new(true),
            drawn: Cell::new(0),
            misses: Cell::new(0),
        });
        let weak = Rc::downgrade(&shared);
        surface.on_input(move |input| {
            if let Some(shared) = weak.upgrade() {
                shared.take(input, &weak);
            }
        });
        Ok(Self { shared })
    }

    /// Changes the panel's state from outside it, and draws what that changed.
    pub fn update(&self, change: impl FnOnce(&mut S, &mut Tx)) {
        self.shared.host.borrow_mut().runtime_mut().update(change);
        (self.shared.surface.waker())();
    }

    /// How many frames have reached the panel so far. At rest this number stands still.
    pub fn frames_drawn(&self) -> u64 {
        self.shared.drawn.get()
    }

    pub fn read<R>(&self, read: impl FnOnce(&S) -> R) -> R {
        read(&self.shared.host.borrow().runtime().state)
    }
}

impl<S: 'static> Shared<S> {
    fn take(&self, input: Input, weak: &Weak<Self>) {
        // A queued wake may arrive after the panel stopped its display link.
        if matches!(input, Input::Frame) && !self.visible.get() {
            return;
        }
        let mut host = self.host.borrow_mut();
        let mut draws = true;
        match input {
            Input::Frame => {
                let frame = host.frame();
                if std::env::var_os("PERCH_TRACE").is_some() {
                    eprintln!("perch-rune: {frame:?}");
                }
                let misses = if frame.drew || !frame.animating {
                    0
                } else {
                    self.misses.get() + 1
                };
                self.misses.set(misses);
                if frame.drew {
                    self.drawn.set(self.drawn.get() + 1);
                }
                // A panel that can't be drawn, as behind a locked screen, is not tried with every
                // refresh of the display: that would be work for nothing.
                let stuck = misses >= MISSES;
                self.surface.set_animating(frame.animating && !stuck);
                let retry = stuck.then_some(RETRY);
                let weak = Weak::clone(weak);
                *self.alarm.borrow_mut() = frame.wake_after_secs.or(retry).map(|seconds| {
                    perch::after(seconds, move || {
                        if let Some(shared) = weak.upgrade() {
                            (shared.surface.waker())();
                        }
                    })
                });
                draws = false;
            }
            Input::Resized {
                width,
                height,
                scale,
            } => {
                host.resize((width as f32, height as f32), scale as f32);
            }
            Input::Appearance { dark } => host.runtime_mut().set_system_dark(dark),
            Input::PointerMoved { x, y } => host.runtime_mut().pointer_move(x as f32, y as f32),
            Input::PointerLeft => host.runtime_mut().pointer_leave(),
            Input::PointerDown { x, y, button, .. } => match button {
                PointerButton::Primary => host.runtime_mut().pointer_down(x as f32, y as f32),
                PointerButton::Secondary => host.runtime_mut().secondary_down(x as f32, y as f32),
                PointerButton::Other => draws = false,
            },
            Input::PointerUp { x, y, button } => {
                if button == PointerButton::Primary {
                    host.runtime_mut().pointer_up(x as f32, y as f32);
                }
            }
            Input::Scroll {
                x,
                y,
                dx,
                dy,
                precise,
            } => {
                // A wheel counts lines; Rune counts points.
                let step = if precise { 1.0 } else { 16.0 };
                let (dx, dy) = ((-dx * step) as f32, (-dy * step) as f32);
                host.runtime_mut().wheel_xy(x as f32, y as f32, dx, dy);
            }
            Input::Key {
                down: true,
                code,
                text,
                modifiers,
                ..
            } => match keys::event(code, &text, modifiers) {
                Some(event) => host.runtime_mut().key(event),
                None => draws = false,
            },
            Input::Key { .. } => draws = false,
            Input::Shown => {
                self.visible.set(true);
                host.runtime_mut().window_focus(true);
            }
            Input::Hidden => {
                self.visible.set(false);
                self.surface.set_animating(false);
                host.runtime_mut().pointer_leave();
                host.runtime_mut().window_focus(false);
                self.alarm.borrow_mut().take();
            }
        }
        drop(host);
        if draws && self.visible.get() {
            (self.surface.waker())();
        }
    }
}
