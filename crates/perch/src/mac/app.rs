//! For an app that has no event loop of its own: one that lives in the menu bar and nowhere else.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

use crate::Error;

/// Starts AppKit without a Dock icon, calls `setup` once it is there, and runs until the app
/// quits. An app built on a framework with its own loop has no use for this.
pub fn run_in_menu_bar(setup: impl FnOnce()) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    setup();
    app.run();
    Ok(())
}

pub fn quit() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).terminate(None);
    }
}
