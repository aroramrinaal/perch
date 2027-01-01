//! What reaches a panel's surface, for whatever draws in it. Places are in points from the
//! surface's top left, downwards, as every renderer counts them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    Primary,
    Secondary,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub option: bool,
    pub command: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// The surface has this size now, on a display of this scale. Sent once before anything else.
    Resized {
        width: f64,
        height: f64,
        scale: f64,
    },
    /// The system's look changed.
    Appearance {
        dark: bool,
    },
    /// Time to draw: the display is about to refresh, or a wake asked for a frame.
    Frame,
    PointerMoved {
        x: f64,
        y: f64,
    },
    PointerLeft,
    PointerDown {
        x: f64,
        y: f64,
        button: PointerButton,
        clicks: u32,
    },
    PointerUp {
        x: f64,
        y: f64,
        button: PointerButton,
    },
    /// `precise` deltas are points from a trackpad; the others are lines from a wheel.
    Scroll {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        precise: bool,
    },
    Key {
        down: bool,
        /// The key's place on the keyboard, as macOS numbers it.
        code: u16,
        /// What it types, if anything.
        text: String,
        repeat: bool,
        modifiers: Modifiers,
    },
    /// The panel came on the screen, or left it.
    Shown,
    Hidden,
}
