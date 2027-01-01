//! Where everything in the item lies, worked out from a look and the width of its words. Points,
//! from the item's bottom left.

use crate::geometry::Rect;
use crate::look::{Aside, Look, Style};

const LEAD: f64 = 5.0;
const GAP: f64 = 5.0;
const SIGN: f64 = 11.0;
const SQUARE: f64 = 8.0;
/// The room the square stands in, and where a click means it: more than it looks, since it is small.
pub(crate) const STOP_ROOM: f64 = 22.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Frames {
    pub width: f64,
    pub pill: Rect,
    pub mark: Rect,
    pub words: Rect,
    pub sign: Rect,
    pub stop: Rect,
}

/// `words_width` is what the look's words measure in the item's font, and `least` the width the
/// item may not go under.
pub(crate) fn frames(look: &Look, style: &Style, words_width: f64, least: f64) -> Frames {
    let (w, h) = look.mark.size;
    let mark_width = if h > 0.0 {
        (style.mark_height * f64::from(w) / f64::from(h)).ceil()
    } else {
        style.mark_height
    };
    let mark_y = (style.height - style.mark_height) / 2.0;
    let mark = Rect::new(LEAD, mark_y, mark_width, style.mark_height);
    let mut x = mark.right();

    let mut words = Rect::default();
    let mut sign = Rect::default();
    match &look.aside {
        Aside::Words(text) if !text.is_empty() => {
            let width = words_width.min(style.words_width).ceil();
            words = Rect::new(x + GAP, 0.0, width, style.height);
            x = words.right();
        }
        Aside::Sign(_) => {
            sign = Rect::new(x + GAP, (style.height - SIGN) / 2.0, SIGN, SIGN);
            x = sign.right();
        }
        // The square keeps its distance from the mark.
        _ if look.stop => x += GAP,
        _ => {}
    }

    let trail = match (look.stop, look.pill) {
        (true, _) => STOP_ROOM + 2.0,
        (false, true) => 8.0,
        (false, false) => LEAD,
    };
    let width = (x + trail).max(least).ceil();
    let stop = if look.stop {
        let room = width - 2.0 - STOP_ROOM;
        Rect::new(
            room + (STOP_ROOM - SQUARE) / 2.0,
            (style.height - SQUARE) / 2.0,
            SQUARE,
            SQUARE,
        )
    } else {
        Rect::default()
    };
    Frames {
        width,
        pill: Rect::new(0.0, 0.0, width, style.height),
        mark,
        words,
        sign,
        stop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{Mark, Sign};

    fn look() -> Look {
        Look::new(Mark::new(18.0, 18.0))
    }

    #[test]
    fn a_mark_alone_is_as_narrow_as_any_icon() {
        let frames = frames(&look(), &Style::default(), 0.0, 0.0);
        assert_eq!(frames.width, 28.0);
        assert_eq!(frames.mark, Rect::new(5.0, 2.0, 18.0, 18.0));
    }

    #[test]
    fn words_widen_it_and_are_cut_at_the_style_s_width() {
        let style = Style::default();
        let short = frames(&look().words("Chrome"), &style, 44.2, 0.0);
        assert_eq!(short.words, Rect::new(28.0, 0.0, 45.0, 22.0));
        assert_eq!(short.width, 81.0);
        let long = frames(&look().words("A very long name"), &style, 400.0, 0.0);
        assert_eq!(long.words.w, style.words_width);
    }

    #[test]
    fn the_square_stands_at_the_end_however_wide_the_item_was_held() {
        let style = Style::default();
        let tight = frames(&look().words("Go").stop(), &style, 16.0, 0.0);
        let held = frames(&look().words("Go").stop(), &style, 16.0, 140.0);
        assert_eq!(held.width, 140.0);
        assert_eq!(held.stop.x - tight.stop.x, 140.0 - tight.width);
        assert_eq!(held.words, tight.words);
    }

    #[test]
    fn a_square_alone_keeps_its_distance_from_the_mark() {
        let frames = frames(&look().stop(), &Style::default(), 0.0, 0.0);
        assert_eq!(frames.width, 52.0);
    }

    #[test]
    fn where_there_is_no_room_a_sign_stands_for_the_words() {
        let tight = look()
            .words("Waiting for you")
            .or_sign(Sign::Question)
            .tight();
        assert_eq!(tight.aside, crate::look::Aside::Sign(Sign::Question));
        assert_eq!(
            look().words("Notes").stop().tight().aside,
            crate::look::Aside::Nothing
        );
    }

    #[test]
    fn a_sign_takes_the_place_of_words() {
        let frames = frames(&look().sign(Sign::Check), &Style::default(), 0.0, 0.0);
        assert_eq!(frames.sign.x, 28.0);
        assert_eq!(frames.width, 47.0);
    }

    #[test]
    fn a_wide_mark_keeps_its_shape() {
        let wide = Look::new(Mark::new(36.0, 18.0));
        assert_eq!(frames(&wide, &Style::default(), 0.0, 0.0).mark.w, 36.0);
    }
}
