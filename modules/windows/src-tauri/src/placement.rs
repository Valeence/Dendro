//! Where a window goes, in physical pixels of the whole desktop. A screen to the left of the main
//! one or above it has negative coordinates.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// Windows may round what it is asked for.
const TOLERANCE: i64 = 2;

/// The place of a window of this size, centred vertically. A size too large for the screen is
/// reduced to it.
pub fn target(screen: Rect, width: i32, height: i32, align: Align) -> Option<Rect> {
    if width <= 0 || height <= 0 || screen.width <= 0 || screen.height <= 0 {
        return None;
    }
    let (width, height) = (width.min(screen.width), height.min(screen.height));
    let spare = screen.width - width;
    let left = match align {
        Align::Left => 0,
        Align::Center => spare / 2,
        Align::Right => spare,
    };
    Some(Rect {
        x: screen.x.checked_add(left)?,
        y: screen.y.checked_add((screen.height - height) / 2)?,
        width,
        height,
    })
}

fn near(a: i64, b: i64) -> bool {
    (a - b).abs() <= TOLERANCE
}

pub fn matches(actual: Rect, desired: Rect) -> bool {
    [
        (actual.x, desired.x),
        (actual.y, desired.y),
        (actual.width, desired.width),
        (actual.height, desired.height),
    ]
    .iter()
    .all(|&(a, b)| near(a.into(), b.into()))
}

/// Whether a window covers its whole screen, measured on the four edges.
pub fn full(
    bounds: Rect,
    screen: Rect,
    minimized: bool,
    maximized: bool,
    borderless: bool,
) -> bool {
    if minimized || (maximized && !borderless) {
        return false;
    }
    let right = |r: Rect| i64::from(r.x) + i64::from(r.width);
    let bottom = |r: Rect| i64::from(r.y) + i64::from(r.height);
    near(bounds.x.into(), screen.x.into())
        && near(bounds.y.into(), screen.y.into())
        && near(right(bounds), right(screen))
        && near(bottom(bounds), bottom(screen))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: Rect = Rect {
        x: 0,
        y: 0,
        width: 5120,
        height: 1440,
    };

    #[test]
    fn a_window_is_centred_to_the_pixel() {
        for (width, x) in [(2560, 1280), (2733, 1193), (3200, 960), (5120, 0)] {
            assert_eq!(
                target(WIDE, width, 1440, Align::Center),
                Some(Rect { x, width, ..WIDE })
            );
        }
    }

    #[test]
    fn a_screen_can_have_negative_coordinates() {
        let screen = Rect {
            x: -5120,
            y: -200,
            ..WIDE
        };
        for (align, x) in [
            (Align::Left, -5120),
            (Align::Center, -3760),
            (Align::Right, -2400),
        ] {
            assert_eq!(
                target(screen, 2400, 1199, align),
                Some(Rect {
                    x,
                    y: -80,
                    width: 2400,
                    height: 1199
                })
            );
        }
    }

    #[test]
    fn a_size_too_large_becomes_the_whole_screen() {
        assert_eq!(target(WIDE, 9000, 9000, Align::Right), Some(WIDE));
        assert_eq!(target(WIDE, 0, 500, Align::Left), None);
        assert_eq!(target(WIDE, 800, -1, Align::Left), None);
        let far = Rect {
            x: i32::MAX,
            ..WIDE
        };
        assert_eq!(target(far, 800, 500, Align::Right), None);
    }

    #[test]
    fn full_screen_depends_on_the_edges_and_the_state() {
        assert!(!full(WIDE, WIDE, true, false, true));
        assert!(!full(WIDE, WIDE, false, true, false));
        assert!(full(WIDE, WIDE, false, true, true));
        let moved = Rect {
            x: 2,
            width: 5121,
            ..WIDE
        };
        assert!(matches(moved, WIDE));
        assert!(!full(moved, WIDE, false, false, true));
        let narrow = Rect {
            x: 2,
            width: 5116,
            ..WIDE
        };
        assert!(!matches(narrow, WIDE));
        assert!(full(narrow, WIDE, false, false, true));
    }
}
