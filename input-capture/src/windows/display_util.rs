use input_event::display::{DisplayEdge, DisplayRect, EdgeInsets};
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

/// Whether a crossing toward `pos` from `point`, a point on a display, lies
/// outside the space that display's taskbar and other panels reserve
/// (`insets`, by display index). A point on no display counts as open.
pub(crate) fn crossing_is_open(
    point: (i32, i32),
    displays: &[RECT],
    insets: &[EdgeInsets],
    pos: Position,
) -> bool {
    let Some((index, display)) = displays
        .iter()
        .enumerate()
        .find(|(_, display)| is_within_dp_region(point, display))
    else {
        return true;
    };
    let (Ok(width), Ok(height)) = (
        u32::try_from(display.right - display.left),
        u32::try_from(display.bottom - display.top),
    ) else {
        return true;
    };
    let Some(rect) = DisplayRect::new(display.left, display.top, width, height) else {
        return true;
    };
    let (edge, cross) = match pos {
        Position::Left => (DisplayEdge::Left, point.1),
        Position::Right => (DisplayEdge::Right, point.1),
        Position::Top => (DisplayEdge::Top, point.0),
        Position::Bottom => (DisplayEdge::Bottom, point.0),
    };
    insets
        .get(index)
        .copied()
        .unwrap_or_default()
        .is_open(rect, edge, cross)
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
    fn crossings_beside_the_taskbar_are_refused() {
        // A 2560x1440 display with a 48px taskbar along the bottom, and a
        // second display to its right with no panels.
        let displays = [rect(0, 0, 2560, 1440), rect(2560, 0, 4480, 1080)];
        let insets = [
            EdgeInsets {
                bottom: 48,
                ..EdgeInsets::ZERO
            },
            EdgeInsets::ZERO,
        ];
        assert!(!crossing_is_open(
            (0, 1400),
            &displays,
            &insets,
            Position::Left
        ));
        assert!(crossing_is_open(
            (0, 1391),
            &displays,
            &insets,
            Position::Left
        ));
        // The edge the taskbar runs along stays whole.
        assert!(crossing_is_open(
            (100, 1439),
            &displays,
            &insets,
            Position::Bottom
        ));
        // The other display has nothing reserved.
        assert!(crossing_is_open(
            (4479, 1079),
            &displays,
            &insets,
            Position::Right
        ));
        // Off every display, and displays with no known insets, are open.
        assert!(crossing_is_open(
            (-5, -5),
            &displays,
            &insets,
            Position::Left
        ));
        assert!(crossing_is_open((0, 1400), &displays, &[], Position::Left));
    }
}
