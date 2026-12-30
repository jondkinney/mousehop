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

/// returns whether the given position is within the display bounds with respect to the given
/// barrier position
///
/// # Arguments
///
/// * `x`:
/// * `y`:
/// * `displays`:
/// * `pos`:
///
/// returns: bool
///
fn in_bounds(point: (i32, i32), displays: &[RECT], pos: Position) -> bool {
    displays
        .iter()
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
    in_display_region(prev_pos, displays) && !in_bounds(curr_pos, displays, pos)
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

/// Where Windows leaves the cursor after a move from `prev` to `point`: the low-level hook reports
/// the unclipped point, but the cursor itself stops at the edge of the display.
pub(crate) fn settle_point(prev: (i32, i32), point: (i32, i32), displays: &[RECT]) -> (i32, i32) {
    if in_display_region(point, displays) || !in_display_region(prev, displays) {
        point
    } else {
        clamp_to_display_bounds(displays, prev, point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPLAYS: [RECT; 1] = [RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    }];

    #[test]
    fn a_continued_push_reaches_the_barrier_again() {
        let first = (960, 1082);
        let second = (960, 1081);
        assert_eq!(
            entered_barrier((960, 1078), first, &DISPLAYS),
            Some(Position::Bottom)
        );
        // measured from the unclipped point, the second push is not a crossing
        assert_eq!(entered_barrier(first, second, &DISPLAYS), None);
        let settled = settle_point((960, 1078), first, &DISPLAYS);
        assert_eq!(settled, (960, 1079));
        assert_eq!(
            entered_barrier(settled, second, &DISPLAYS),
            Some(Position::Bottom)
        );
    }

    #[test]
    fn only_a_point_pushed_off_a_display_is_clamped() {
        assert_eq!(settle_point((960, 500), (960, 503), &DISPLAYS), (960, 503));
        // the previous position is on no display, e.g. after a layout change
        assert_eq!(settle_point((-5, 1200), (-5, 1203), &DISPLAYS), (-5, 1203));
    }
}
