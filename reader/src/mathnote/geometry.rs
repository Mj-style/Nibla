//! Boxes around strokes and symbols.

/// A box: its top left corner and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box2 {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Box2 {
    /// The smallest box that holds all the others.
    pub fn around(boxes: impl Iterator<Item = Self>) -> Self {
        let (mut x, mut y) = (f64::INFINITY, f64::INFINITY);
        let (mut x2, mut y2) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for b in boxes {
            x = x.min(b.x);
            y = y.min(b.y);
            x2 = x2.max(b.x2());
            y2 = y2.max(b.y2());
        }
        Self { x, y, w: x2 - x, h: y2 - y }
    }

    pub fn x2(&self) -> f64 {
        self.x + self.w
    }

    pub fn y2(&self) -> f64 {
        self.y + self.h
    }

    pub fn cx(&self) -> f64 {
        self.x + self.w / 2.0
    }

    pub fn cy(&self) -> f64 {
        self.y + self.h / 2.0
    }

    pub fn diagonal(&self) -> f64 {
        (self.w * self.w + self.h * self.h).sqrt()
    }

    pub fn overlaps(&self, o: &Self) -> bool {
        self.x < o.x2() && o.x < self.x2() && self.y < o.y2() && o.y < self.y2()
    }

    /// The empty space between two boxes, sideways and up or down.
    pub fn gaps(&self, o: &Self) -> (f64, f64) {
        ((self.x - o.x2()).max(o.x - self.x2()).max(0.0), (self.y - o.y2()).max(o.y - self.y2()).max(0.0))
    }
}

/// A stroke in MathNote's own units (pixels, with a pen 2 pixels wide).
#[derive(Debug, Clone)]
pub struct Ink {
    pub points: Vec<(f64, f64)>,
    pub bbox: Box2,
    pub width: f64,
}

impl Ink {
    /// `points` must not be empty.
    pub fn new(points: Vec<(f64, f64)>) -> Self {
        // A dot gets a box this big, so that it can join the strokes near it.
        const SMALLEST: f64 = 6.0;
        let span = |values: &dyn Fn(&(f64, f64)) -> f64| {
            let low = points.iter().map(values).fold(f64::INFINITY, f64::min);
            let high = points.iter().map(values).fold(f64::NEG_INFINITY, f64::max);
            if high - low < SMALLEST {
                ((low + high) / 2.0 - SMALLEST / 2.0, SMALLEST)
            } else {
                (low, high - low)
            }
        };
        let ((x, w), (y, h)) = (span(&|p| p.0), span(&|p| p.1));
        Self { bbox: Box2 { x, y, w, h }, points, width: 2.0 }
    }
}
