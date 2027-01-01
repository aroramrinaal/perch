//! Colours as Core Animation takes them.

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGColor;

use crate::look::Ink;

/// The menu bar's own text colour, let through `alpha`.
pub(crate) fn bar(dark: bool, alpha: f32) -> CFRetained<CGColor> {
    CGColor::new_generic_gray(if dark { 1.0 } else { 0.0 }, f64::from(alpha))
}

pub(crate) fn ink(ink: Ink, dark: bool) -> CFRetained<CGColor> {
    match ink {
        Ink::Bar => bar(dark, 1.0),
        Ink::Faint(alpha) => bar(dark, alpha),
        Ink::Own { on_dark, on_light } => {
            let [r, g, b] = if dark { on_dark } else { on_light }.parts();
            CGColor::new_srgb(r, g, b, 1.0)
        }
    }
}
