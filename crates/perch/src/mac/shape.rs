//! A `Path` as Core Graphics draws it: scaled to its place, and turned over, since layers count
//! upwards from the bottom and paths are written from the top.

use std::ptr::null;

use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGMutablePath;

use crate::path::{Path, Seg};

/// `scale` turns the path's units into points, and `height` is that of the box it is drawn in.
pub(crate) fn path(path: &Path, scale: f64, height: f64) -> CFRetained<CGMutablePath> {
    let out = CGMutablePath::new();
    let to = Some(&*out);
    let x = |v: f32| f64::from(v) * scale;
    let y = |v: f32| height - f64::from(v) * scale;
    for seg in &path.segs {
        // SAFETY: `out` is a live mutable path, and a null transform means none.
        unsafe {
            match *seg {
                Seg::Move(px, py) => CGMutablePath::move_to_point(to, null(), x(px), y(py)),
                Seg::Line(px, py) => CGMutablePath::add_line_to_point(to, null(), x(px), y(py)),
                Seg::Curve([ax, ay, bx, by, px, py]) => CGMutablePath::add_curve_to_point(
                    to,
                    null(),
                    x(ax),
                    y(ay),
                    x(bx),
                    y(by),
                    x(px),
                    y(py),
                ),
                Seg::Close => CGMutablePath::close_subpath(to),
                Seg::Circle(cx, cy, r) => {
                    let r = f64::from(r) * scale;
                    let rect = CGRect::new(
                        CGPoint::new(x(cx) - r, y(cy) - r),
                        CGSize::new(r * 2.0, r * 2.0),
                    );
                    CGMutablePath::add_ellipse_in_rect(to, null(), rect);
                }
                Seg::RoundRect([rx, ry, w, h], radius) => {
                    let (w, h) = (f64::from(w) * scale, f64::from(h) * scale);
                    let radius = (f64::from(radius) * scale).min(w / 2.0).min(h / 2.0);
                    let rect = CGRect::new(CGPoint::new(x(rx), y(ry) - h), CGSize::new(w, h));
                    CGMutablePath::add_rounded_rect(to, null(), rect, radius, radius);
                }
            }
        }
    }
    out
}
