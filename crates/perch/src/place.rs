//! Where a panel goes: under what it belongs to, centred on it, and wholly on that screen.

use crate::geometry::Rect;

/// AppKit can report a placeholder window below the desktop before placing an item.
/// Use the full display here, since its visible frame excludes the menu bar itself.
pub(crate) fn on_display(anchor: Rect, display: Rect) -> bool {
    anchor.w > 0.0 && anchor.h > 0.0 && display.contains(anchor.mid_x(), anchor.y + anchor.h / 2.0)
}

/// `anchor` is the icon, `screen` what of its display is free of the menu bar and the Dock.
/// `gap` is kept between icon and panel and `margin` between the panel and the screen's edges.
pub fn under(anchor: Rect, size: (f64, f64), screen: Rect, gap: f64, margin: f64) -> Rect {
    let (w, h) = size;
    let left = screen.x + margin;
    let right = (screen.right() - margin - w).max(left);
    let x = (anchor.mid_x() - w / 2.0).clamp(left, right);
    let top = anchor.y.min(screen.top()) - gap;
    let y = (top - h).max(screen.y + margin);
    Rect::new(x.round(), y.round(), w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0.0, 0.0, 1440.0, 876.0);

    #[test]
    fn ignores_unplaced_items_but_accepts_displays_with_negative_origins() {
        let screen = Rect::new(0.0, 0.0, 1440.0, 900.0);
        assert!(!on_display(Rect::new(8.0, -26.0, 28.0, 22.0), screen));
        assert!(!on_display(Rect::default(), screen));
        assert!(!on_display(Rect::new(f64::NAN, 876.0, 28.0, 24.0), screen));
        assert!(on_display(Rect::new(8.0, 876.0, 28.0, 24.0), screen));
        let left = Rect::new(-1440.0, -100.0, 1440.0, 900.0);
        assert!(on_display(Rect::new(-80.0, 776.0, 28.0, 24.0), left));
    }

    #[test]
    fn it_hangs_centred_under_the_icon() {
        let icon = Rect::new(1000.0, 876.0, 28.0, 24.0);
        let panel = under(icon, (320.0, 400.0), SCREEN, 6.0, 8.0);
        assert_eq!(panel, Rect::new(854.0, 470.0, 320.0, 400.0));
    }

    #[test]
    fn it_stays_on_the_screen_beside_the_right_edge() {
        let icon = Rect::new(1400.0, 876.0, 28.0, 24.0);
        let panel = under(icon, (320.0, 400.0), SCREEN, 6.0, 8.0);
        assert_eq!(panel.right(), 1432.0);
    }

    #[test]
    fn a_panel_taller_than_the_screen_starts_at_its_foot() {
        let icon = Rect::new(700.0, 876.0, 28.0, 24.0);
        let panel = under(icon, (320.0, 2000.0), SCREEN, 6.0, 8.0);
        assert_eq!(panel.y, 8.0);
    }
}
