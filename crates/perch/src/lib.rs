//! A living menu bar item and a floating panel for macOS apps written in Rust.
//!
//! The item is drawn with Core Animation layers inside the menu bar's own button, so it can be
//! what no image-and-title item can: a mark in a pill, with words beside it, in the app's own
//! colours on a light bar and a dark one, easing from one state to the next. An app describes
//! what to show as a [`Look`]; the crate does the rest, and does nothing at all while at rest.

mod geometry;
mod input;
mod layout;
mod look;
pub mod pace;
mod path;
pub mod place;
mod sink;

#[cfg(target_os = "macos")]
mod mac;

pub use geometry::Rect;
pub use input::{Input, Modifiers, PointerButton};
pub use look::{Aside, Ink, Look, Mark, Motion, Part as MarkPart, Rgb, Sign, Style};
pub use path::Path;

#[cfg(target_os = "macos")]
pub use mac::app::{come_forward, quit, run_in_menu_bar};
#[cfg(target_os = "macos")]
pub use mac::main_thread::{Timer, after, post as on_main};
#[cfg(target_os = "macos")]
pub use mac::menu_bar_app::MenuBarApp;
#[cfg(target_os = "macos")]
pub use mac::pacer::Pacer;
#[cfg(target_os = "macos")]
pub use mac::panel::{Closed, FloatingPanel, Material, PanelStyle};
#[cfg(target_os = "macos")]
pub use mac::status_item::{Button, Click, Part, StatusItem};
#[cfg(target_os = "macos")]
pub use mac::surface::Surface;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// AppKit is only for the main thread.
    NotMainThread,
    /// macOS gave the item no button to draw in.
    NoButton,
    /// This Mac has no Metal layer to draw a panel into.
    NoMetal,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotMainThread => "this is only for the main thread",
            Self::NoButton => "macOS gave the menu bar item no button",
            Self::NoMetal => "this Mac has no Metal layer to draw a panel into",
        })
    }
}

impl std::error::Error for Error {}
