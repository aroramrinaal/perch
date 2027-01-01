//! What the item shows at one moment: a mark, and what stands beside it. A look is plain data, so
//! an app builds one from its own state and hands it over; nothing here touches the screen.

use crate::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u32);

impl Rgb {
    pub(crate) fn parts(self) -> [f64; 3] {
        let part = |shift: u32| f64::from((self.0 >> shift) & 0xff) / 255.0;
        [part(16), part(8), part(0)]
    }
}

/// What a part of the mark is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    /// The colour of the menu bar's own text and icons: light on a dark bar, dark on a light one.
    Bar,
    /// That colour, let through this much.
    Faint(f32),
    /// A colour of the app's own, one for each kind of bar.
    Own { on_dark: Rgb, on_light: Rgb },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Still,
    /// Fades down to `low` and back, once every `period` seconds.
    Breathe {
        low: f32,
        period: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub path: Path,
    pub ink: Ink,
    pub motion: Motion,
}

impl Part {
    pub fn new(path: Path, ink: Ink) -> Self {
        Self {
            path,
            ink,
            motion: Motion::Still,
        }
    }

    pub fn breathe(mut self, low: f32, period: f32) -> Self {
        self.motion = Motion::Breathe { low, period };
        self
    }
}

/// The app's mark, in parts that can each have a colour and a motion of their own. It is drawn as
/// high as the item's style says, whatever `size` its paths are written in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub size: (f32, f32),
    pub parts: Vec<Part>,
}

impl Mark {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            size: (width, height),
            parts: Vec::new(),
        }
    }

    pub fn part(mut self, part: Part) -> Self {
        self.parts.push(part);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Check,
    Bang,
    Question,
}

/// What stands beside the mark.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Aside {
    #[default]
    Nothing,
    /// A word or two. Longer ones are cut at the style's width.
    Words(String),
    Sign(Sign),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub mark: Mark,
    pub aside: Aside,
    /// The mark and its aside sit in a soft pill, as they do while something goes on.
    pub pill: bool,
    /// A small square at the end. A click on it is told apart from a click elsewhere.
    pub stop: bool,
    /// While one such look follows another the item only grows, so the icons beside it stay put.
    pub keep_width: bool,
    /// What stands for the aside's words where the menu bar has no room for them, as beside a
    /// notch. Without one, the words are simply left out.
    pub or_sign: Option<Sign>,
    /// For the tooltip and for VoiceOver, where there is room.
    pub words: String,
}

impl Look {
    pub fn new(mark: Mark) -> Self {
        Self {
            mark,
            ..Self::default()
        }
    }

    pub fn pill(mut self) -> Self {
        self.pill = true;
        self
    }

    pub fn words(mut self, text: impl Into<String>) -> Self {
        self.aside = Aside::Words(text.into());
        self.pill = true;
        self
    }

    pub fn sign(mut self, sign: Sign) -> Self {
        self.aside = Aside::Sign(sign);
        self.pill = true;
        self
    }

    pub fn stop(mut self) -> Self {
        self.stop = true;
        self.pill = true;
        self
    }

    pub fn keep_width(mut self) -> Self {
        self.keep_width = true;
        self
    }

    pub fn or_sign(mut self, sign: Sign) -> Self {
        self.or_sign = Some(sign);
        self
    }

    /// The look as it is drawn where there is no room for words.
    pub(crate) fn tight(mut self) -> Self {
        if matches!(self.aside, Aside::Words(_)) {
            self.aside = self.or_sign.map_or(Aside::Nothing, Aside::Sign);
        }
        self
    }

    pub fn says(mut self, words: impl Into<String>) -> Self {
        self.words = words.into();
        self
    }
}

/// Sizes of the item, in points. The defaults are those of an icon that sits well among Apple's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub height: f64,
    pub mark_height: f64,
    pub font_size: f64,
    /// The longest an aside's words may be.
    pub words_width: f64,
    /// How much of the bar's text colour the pill is filled with, and how much for a user who
    /// asked for more contrast.
    pub pill_fill: f32,
    pub pill_fill_contrast: f32,
    /// Seconds a change takes.
    pub ease: f64,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            height: 22.0,
            mark_height: 18.0,
            font_size: 12.5,
            words_width: 110.0,
            pill_fill: 0.14,
            pill_fill_contrast: 0.32,
            ease: 0.18,
        }
    }
}
