//! Rectangle and point conversion (WN4).

use appraiser_shell::platform::{Point, Rect};
use windows::Win32::Foundation::{POINT, RECT};

pub fn rect_from(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

pub fn point_from(p: POINT) -> Point {
    Point { x: p.x, y: p.y }
}

pub fn to_point(p: Point) -> POINT {
    POINT { x: p.x, y: p.y }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions() {
        let r = rect_from(RECT {
            left: -1280,
            top: -200,
            right: 0,
            bottom: 824,
        });
        assert_eq!((r.width(), r.height()), (1280, 1024));
        assert_eq!(
            point_from(to_point(Point { x: -5, y: 7 })),
            Point { x: -5, y: 7 }
        );
    }
}
