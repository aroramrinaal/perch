//! The font an aside's words are set in, and how wide they come out.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSFont, NSFontAttributeName, NSFontWeightMedium};
use objc2_foundation::{NSDictionary, NSSize, NSString};

pub(crate) fn font(size: f64) -> Retained<NSFont> {
    // SAFETY: the weight is one of AppKit's own constants.
    NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightMedium })
}

pub(crate) fn width(text: &str, font: &NSFont) -> f64 {
    let text = NSString::from_str(text);
    // SAFETY: the key is AppKit's own constant, and a font is what it asks for.
    let size: NSSize = unsafe {
        let font: &AnyObject = font;
        let with = NSDictionary::from_slices(&[NSFontAttributeName], &[font]);
        msg_send![&*text, sizeWithAttributes: &*with]
    };
    size.width
}
