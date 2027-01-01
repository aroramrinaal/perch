//! The item's picture, as layers the system itself composes and moves. Once a look is handed
//! over, nothing of it runs in this process: a breathing mark costs the app no work at all.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSFont;
use objc2_core_foundation::{CFType, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNumber, NSString, ns_string};
use objc2_quartz_core::{
    CABasicAnimation, CALayer, CAMediaTiming, CAMediaTimingFunction, CAShapeLayer, CATextLayer,
    CATransaction, CATransition, kCAAlignmentLeft, kCALineCapRound, kCALineJoinRound,
    kCAMediaTimingFunctionEaseInEaseOut, kCAMediaTimingFunctionEaseOut, kCATruncationEnd,
};

use super::{color, shape};
use crate::geometry::Rect;
use crate::layout::Frames;
use crate::look::{Aside, Look, Mark, Motion, Sign, Style};
use crate::path::Path;

const SIGN_BOX: f32 = 11.0;

pub(crate) struct Layers {
    pub root: Retained<CALayer>,
    /// As high as the style says, and in the middle of whatever height the bar has.
    content: Retained<CALayer>,
    pub(super) black: bool,
    pill: Retained<CALayer>,
    mark: Retained<CALayer>,
    parts: Vec<Retained<CAShapeLayer>>,
    words: Retained<CATextLayer>,
    sign: Retained<CAShapeLayer>,
    stop: Retained<CALayer>,
}

fn cg(rect: Rect) -> CGRect {
    CGRect::new(CGPoint::new(rect.x, rect.y), CGSize::new(rect.w, rect.h))
}

fn sign_path(sign: Sign) -> Path {
    match sign {
        Sign::Check => Path::new()
            .move_to(1.8, 6.0)
            .line_to(4.6, 8.8)
            .line_to(9.4, 2.6),
        Sign::Bang => Path::new()
            .move_to(5.5, 1.6)
            .line_to(5.5, 6.4)
            .move_to(5.5, 9.4)
            .line_to(5.5, 9.4),
        Sign::Question => Path::new()
            .move_to(3.2, 3.6)
            .curve_to((3.2, 0.9), (7.8, 0.9), (7.8, 3.5))
            .curve_to((7.8, 5.2), (5.5, 5.2), (5.5, 6.9))
            .move_to(5.5, 9.5)
            .line_to(5.5, 9.5),
    }
}

impl Layers {
    pub fn new(style: &Style, font: &NSFont, black: bool) -> Self {
        let root = CALayer::new();
        let content = CALayer::new();
        let pill = CALayer::new();
        let mark = CALayer::new();
        let words = CATextLayer::new();
        let sign = CAShapeLayer::new();
        let stop = CALayer::new();

        pill.setCornerRadius(style.height / 2.0);
        pill.setOpacity(0.0);
        // SAFETY: an NSFont is a CTFont under another name, which is what a text layer takes.
        unsafe {
            let font: &AnyObject = font;
            words.setFont(Some(&*std::ptr::from_ref(font).cast::<CFType>()));
        }
        words.setFontSize(style.font_size);
        // SAFETY: both are Core Animation's own constants.
        unsafe {
            words.setTruncationMode(kCATruncationEnd);
            words.setAlignmentMode(kCAAlignmentLeft);
        }
        words.setOpacity(0.0);
        sign.setFillColor(None);
        sign.setLineWidth(1.7);
        // SAFETY: as above.
        unsafe {
            sign.setLineCap(kCALineCapRound);
            sign.setLineJoin(kCALineJoinRound);
        }
        sign.setOpacity(0.0);
        stop.setCornerRadius(2.0);
        stop.setOpacity(0.0);

        root.addSublayer(&content);
        for layer in [&pill, &mark, &**words, &**sign, &stop] {
            content.addSublayer(layer);
        }
        Self {
            root,
            content,
            black,
            pill,
            mark,
            parts: Vec::new(),
            words,
            sign,
            stop,
        }
    }

    /// Draws `look`. `was` is what it drew before, if anything, so only what differs is touched.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        look: &Look,
        was: Option<(&Look, &Frames)>,
        frames: &Frames,
        style: &Style,
        bar_height: f64,
        dark: bool,
        scale: f64,
        line_height: f64,
        ease: f64,
        pill_fill: f32,
    ) {
        let first = was.is_none();
        // A narrower item is cut at once, so what is in it takes its place at once too.
        let shrinks = was.is_some_and(|(_, old)| frames.width < old.width);
        CATransaction::begin();
        CATransaction::setDisableActions(first || ease <= 0.0);
        CATransaction::setAnimationDuration(ease);
        // SAFETY: Core Animation's own constant.
        let out = CAMediaTimingFunction::functionWithName(unsafe { kCAMediaTimingFunctionEaseOut });
        CATransaction::setAnimationTimingFunction(Some(&out));

        still(shrinks, || {
            let y = ((bar_height - style.height) / 2.0).round();
            self.content
                .setFrame(cg(Rect::new(0.0, y, frames.width, style.height)));
            self.pill.setFrame(cg(frames.pill));
            self.stop.setFrame(cg(frames.stop));
        });
        self.pill.setOpacity(if look.pill { 1.0 } else { 0.0 });
        self.stop.setOpacity(if look.stop { 1.0 } else { 0.0 });

        if was.is_none_or(|(old, _)| old.mark != look.mark) {
            if !first && ease > 0.0 {
                self.mark
                    .addAnimation_forKey(&crossfade(ease), Some(ns_string!("change")));
            }
            still(true, || {
                self.draw_mark(
                    &look.mark,
                    frames.mark,
                    dark || self.black,
                    scale,
                    ease > 0.0,
                )
            });
        }
        still(true, || self.mark.setFrame(cg(frames.mark)));

        match &look.aside {
            Aside::Words(text) if !text.is_empty() => {
                if !matches!(was, Some((Look { aside: Aside::Words(old), .. }, _)) if old == text) {
                    if !first && ease > 0.0 {
                        self.words
                            .addAnimation_forKey(&crossfade(ease), Some(ns_string!("change")));
                    }
                    still(true, || {
                        let height = line_height.ceil();
                        let y = ((style.height - height) / 2.0).round();
                        let frame = Rect::new(frames.words.x, y, frames.words.w, height);
                        self.words.setFrame(cg(frame));
                        self.words.setContentsScale(scale);
                        // SAFETY: a text layer takes a string.
                        unsafe {
                            let text: &AnyObject = &NSString::from_str(text);
                            self.words.setString(Some(text));
                        }
                    });
                }
                self.words.setOpacity(1.0);
                still(true, || self.sign.setOpacity(0.0));
            }
            Aside::Sign(sign) => {
                still(true, || {
                    self.sign.setFrame(cg(frames.sign));
                    let scale = frames.sign.w / f64::from(SIGN_BOX);
                    let path = shape::path(&sign_path(*sign), scale, frames.sign.h);
                    self.sign.setPath(Some(&path));
                });
                self.sign.setOpacity(1.0);
                still(true, || self.words.setOpacity(0.0));
            }
            // What was beside the mark goes at once: for a moment both would need room.
            _ => still(true, || {
                self.words.setOpacity(0.0);
                self.sign.setOpacity(0.0);
            }),
        }
        still(true, || self.tint(look, pill_fill, dark));
        CATransaction::commit();
    }

    /// The colours, again: for when the bar has turned light or dark.
    pub fn tint(&self, look: &Look, pill_fill: f32, dark: bool) {
        let dark = dark || self.black;
        let bar = color::bar(dark, 1.0);
        let background = if self.black {
            color::bar(false, 1.0)
        } else {
            color::bar(dark, pill_fill)
        };
        self.pill.setBackgroundColor(Some(&background));
        self.stop.setBackgroundColor(Some(&bar));
        self.words.setForegroundColor(Some(&bar));
        self.sign.setStrokeColor(Some(&bar));
        for (layer, part) in self.parts.iter().zip(&look.mark.parts) {
            layer.setFillColor(Some(&color::ink(part.ink, dark)));
        }
    }

    pub fn rescale(&self, scale: f64) {
        still(true, || self.words.setContentsScale(scale));
    }

    fn draw_mark(&mut self, mark: &Mark, frame: Rect, dark: bool, scale: f64, moves: bool) {
        for layer in self.parts.drain(..) {
            layer.removeFromSuperlayer();
        }
        let units = if mark.size.1 > 0.0 {
            frame.h / f64::from(mark.size.1)
        } else {
            1.0
        };
        let bounds = cg(Rect::new(0.0, 0.0, frame.w, frame.h));
        for part in &mark.parts {
            let layer = CAShapeLayer::new();
            layer.setFrame(bounds);
            layer.setContentsScale(scale);
            layer.setPath(Some(&shape::path(&part.path, units, frame.h)));
            layer.setFillColor(Some(&color::ink(part.ink, dark)));
            if let (Motion::Breathe { low, period }, true) = (part.motion, moves) {
                layer.addAnimation_forKey(&breathing(low, period), Some(ns_string!("breathe")));
            }
            self.mark.addSublayer(&layer);
            self.parts.push(layer);
        }
    }
}

/// Runs `change` without the system easing it, when `now` says so.
fn still(now: bool, change: impl FnOnce()) {
    if !now {
        return change();
    }
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

/// The old picture gives way to the new one instead of jumping to it.
fn crossfade(seconds: f64) -> Retained<CATransition> {
    let fade = CATransition::animation();
    fade.setDuration(seconds);
    fade
}

fn breathing(low: f32, period: f32) -> Retained<CABasicAnimation> {
    let fade = CABasicAnimation::animationWithKeyPath(Some(ns_string!("opacity")));
    // SAFETY: opacity is a number.
    unsafe {
        let (from, to): (&AnyObject, &AnyObject) =
            (&NSNumber::new_f32(1.0), &NSNumber::new_f32(low));
        fade.setFromValue(Some(from));
        fade.setToValue(Some(to));
    }
    fade.setDuration(f64::from(period) / 2.0);
    fade.setAutoreverses(true);
    fade.setRepeatCount(f32::INFINITY);
    // SAFETY: Core Animation's own constant.
    let ease = unsafe { kCAMediaTimingFunctionEaseInEaseOut };
    fade.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(ease)));
    fade
}
