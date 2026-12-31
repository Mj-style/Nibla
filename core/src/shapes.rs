//! Finds the shape somebody meant to draw.

use crate::Stroke;

/// A place on the page, in hundredths of a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

/// A perfect shape, close to where it was drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Line { from: Point, to: Point },
    Circle { center: Point, radius: i64 },
    Ellipse { center: Point, long: Point, short: Point },
    Rectangle { corners: [Point; 4] },
    Triangle { corners: [Point; 3] },
    Arrow { tail: Point, tip: Point, wings: [Point; 2] },
}

pub const SMALLEST: i64 = 3600;

pub fn snap(_strokes: &[Stroke]) -> Option<Shape> {
    None
}
