//! A shape to fill, drawn the way an SVG is: from the top left, in units of its own.

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Curve([f32; 6]),
    Close,
    Circle(f32, f32, f32),
    RoundRect([f32; 4], f32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub(crate) segs: Vec<Seg>,
}

impl Path {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn move_to(mut self, x: f32, y: f32) -> Self {
        self.segs.push(Seg::Move(x, y));
        self
    }

    pub fn line_to(mut self, x: f32, y: f32) -> Self {
        self.segs.push(Seg::Line(x, y));
        self
    }

    /// A cubic curve by its two control points and its end.
    pub fn curve_to(mut self, c1: (f32, f32), c2: (f32, f32), end: (f32, f32)) -> Self {
        self.segs
            .push(Seg::Curve([c1.0, c1.1, c2.0, c2.1, end.0, end.1]));
        self
    }

    pub fn close(mut self) -> Self {
        self.segs.push(Seg::Close);
        self
    }

    pub fn circle(mut self, cx: f32, cy: f32, r: f32) -> Self {
        self.segs.push(Seg::Circle(cx, cy, r));
        self
    }

    pub fn round_rect(mut self, x: f32, y: f32, w: f32, h: f32, radius: f32) -> Self {
        self.segs.push(Seg::RoundRect([x, y, w, h], radius));
        self
    }

    /// Dots on a grid, one for every `#` in `rows`: the way a dot-matrix mark is written down.
    /// `pitch` is the distance between two dots' centres and `radius` a dot's own.
    pub fn dots(mut self, rows: &[&str], on: char, pitch: f32, radius: f32) -> Self {
        for (row, line) in rows.iter().enumerate() {
            for (column, c) in line.chars().enumerate() {
                if c == on {
                    let at = |n: usize| (n as f32 + 0.5) * pitch;
                    self.segs.push(Seg::Circle(at(column), at(row), radius));
                }
            }
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.segs.is_empty()
    }
}
