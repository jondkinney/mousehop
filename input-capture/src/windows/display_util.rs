use windows::Win32::Foundation::RECT;

use crate::Position;

fn is_within_dp_region(point: (i32, i32), display: &RECT) -> bool {
    [
        Position::Left,
        Position::Right,
        Position::Top,
        Position::Bottom,
    ]
    .iter()
    .all(|&pos| is_within_dp_boundary(point, display, pos))
}

fn is_within_dp_boundary(point: (i32, i32), display: &RECT, pos: Position) -> bool {
    let (x, y) = point;
    match pos {
        Position::Left => display.left <= x,
        Position::Right => display.right > x,
        Position::Top => display.top <= y,
        Position::Bottom => display.bottom > y,
    }
}

/// returns whether `point`, reached from the display `from`, is still within the display bounds
/// with respect to the given barrier position
///
/// Only displays that share the point's cross-axis coordinate count: a taller display beside
/// `from` does not extend `from`'s own bottom edge. That coordinate is clamped to `from`, so a
/// diagonal push past a corner is still measured against the display it left.
///
/// # Arguments
///
/// * `point`: current position
/// * `from`: display the cursor was on before
/// * `displays`: all displays
/// * `pos`: barrier position
///
/// returns: bool
///
fn in_bounds(point: (i32, i32), from: &RECT, displays: &[RECT], pos: Position) -> bool {
    if in_display_region(point, displays) {
        return true;
    }
    let x = point.0.clamp(from.left, from.right - 1);
    let y = point.1.clamp(from.top, from.bottom - 1);
    displays
        .iter()
        .filter(|d| match pos {
            Position::Left | Position::Right => d.top <= y && y < d.bottom,
            Position::Top | Position::Bottom => d.left <= x && x < d.right,
        })
        .any(|d| is_within_dp_boundary(point, d, pos))
}

fn in_display_region(point: (i32, i32), displays: &[RECT]) -> bool {
    displays.iter().any(|d| is_within_dp_region(point, d))
}

fn moved_across_boundary(
    prev_pos: (i32, i32),
    curr_pos: (i32, i32),
    displays: &[RECT],
    pos: Position,
) -> bool {
    /* was within bounds, but is not anymore */
    displays
        .iter()
        .find(|d| is_within_dp_region(prev_pos, d))
        .is_some_and(|from| !in_bounds(curr_pos, from, displays, pos))
}

pub(crate) fn entered_barrier(
    prev_pos: (i32, i32),
    curr_pos: (i32, i32),
    displays: &[RECT],
) -> Option<Position> {
    [
        Position::Left,
        Position::Right,
        Position::Top,
        Position::Bottom,
    ]
    .into_iter()
    .find(|&pos| moved_across_boundary(prev_pos, curr_pos, displays, pos))
}

///
/// clamp point to display bounds
///
/// # Arguments
///
/// * `prev_point`: coordinates, the cursor was before entering, within bounds of a display
/// * `entry_point`: point to clamp
///
/// returns: (i32, i32), the corrected entry point
///
pub(crate) fn clamp_to_display_bounds(
    display_regions: &[RECT],
    prev_point: (i32, i32),
    point: (i32, i32),
) -> (i32, i32) {
    /* find display where movement came from */
    let display = display_regions
        .iter()
        .find(|&d| is_within_dp_region(prev_point, d))
        .unwrap();

    /* clamp to bounds (inclusive) */
    let (x, y) = point;
    let (min_x, max_x) = (display.left, display.right - 1);
    let (min_y, max_y) = (display.top, display.bottom - 1);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn short_display_beside_a_taller_one_keeps_its_bottom_edge() {
        let displays = [rect(0, 0, 1920, 1080), rect(1920, 0, 3360, 2560)];
        let crossed = |prev, curr| entered_barrier(prev, curr, &displays);
        assert_eq!(crossed((960, 1079), (960, 1082)), Some(Position::Bottom));
        assert_eq!(crossed((2500, 2559), (2500, 2562)), Some(Position::Bottom));
        // moving onto the taller display is not a crossing
        assert_eq!(crossed((1919, 500), (1925, 500)), None);
        assert_eq!(crossed((1919, 1079), (1925, 1085)), None);
        // the taller display's left side is exposed below the short one
        assert_eq!(crossed((1920, 2000), (1915, 2000)), Some(Position::Left));
        assert_eq!(crossed((1920, 500), (1915, 500)), None);
    }

    #[test]
    fn displays_offset_on_both_sides() {
        let displays = [
            rect(-1080, -400, 0, 1520),
            rect(0, 0, 2560, 1440),
            rect(2560, -400, 3640, 1520),
        ];
        let crossed = |prev, curr| entered_barrier(prev, curr, &displays);
        assert_eq!(crossed((1280, 1439), (1280, 1442)), Some(Position::Bottom));
        assert_eq!(crossed((1280, 0), (1280, -3)), Some(Position::Top));
        assert_eq!(crossed((0, 700), (-3, 700)), None);
        assert_eq!(crossed((-1080, 700), (-1083, 700)), Some(Position::Left));
        assert_eq!(crossed((3639, 700), (3642, 700)), Some(Position::Right));
    }

    #[test]
    fn lone_display_crosses_on_every_side_and_past_its_corners() {
        let displays = [rect(0, 0, 1920, 1080)];
        let crossed = |prev, curr| entered_barrier(prev, curr, &displays);
        assert_eq!(crossed((0, 500), (-3, 500)), Some(Position::Left));
        assert_eq!(crossed((1919, 500), (1922, 500)), Some(Position::Right));
        assert_eq!(crossed((960, 0), (960, -3)), Some(Position::Top));
        assert_eq!(crossed((960, 1079), (960, 1082)), Some(Position::Bottom));
        assert_eq!(crossed((0, 1079), (-3, 1082)), Some(Position::Left));
        assert_eq!(crossed((1919, 0), (1922, -3)), Some(Position::Right));
        assert_eq!(crossed((500, 500), (510, 510)), None);
    }

    #[test]
    fn stacked_displays_cross_only_at_the_outer_edge() {
        let displays = [rect(0, 0, 1920, 1080), rect(0, 1080, 1920, 2160)];
        let crossed = |prev, curr| entered_barrier(prev, curr, &displays);
        assert_eq!(crossed((960, 1079), (960, 1082)), None);
        assert_eq!(crossed((960, 2159), (960, 2162)), Some(Position::Bottom));
    }
}
