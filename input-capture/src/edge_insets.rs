//! Keeping crossing edges clear of the host's own panels.
//!
//! Each capture backend reports the space the operating system's panels
//! reserve on every display (Hyprland's `reserved`, the macOS menu bar,
//! the Windows taskbar's work area) as [`EdgeInsets`]. [`EdgeInsetSettings`]
//! carries the user's say over it: detection can be turned off, and any side
//! can be set for every display or for one display by name, for a bar that
//! hides itself, a panel that reserves nothing, or any other setup detection
//! gets wrong. [`EdgeInsetSettings::resolve`] combines the two.

use std::collections::HashMap;

use input_event::display::DisplayRect;
pub use input_event::display::EdgeInsets;

/// A user-set value for any subset of a display's sides. A side left `None`
/// keeps the value from the next level down (see
/// [`EdgeInsetSettings::resolve`]).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InsetOverride {
    pub left: Option<u32>,
    pub top: Option<u32>,
    pub right: Option<u32>,
    pub bottom: Option<u32>,
}

impl InsetOverride {
    /// Returns whether no side is set.
    pub fn is_empty(&self) -> bool {
        self.left.is_none() && self.top.is_none() && self.right.is_none() && self.bottom.is_none()
    }
}

/// How crossing edges stay clear of the host's panels.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EdgeInsetSettings {
    /// Use the space the host's own panels reserve, as the backend detects
    /// it. On by default.
    pub detect: bool,
    /// Sides set for every display.
    pub all: InsetOverride,
    /// Sides set for one display, by the name the backend logs for it.
    /// These win over `all`.
    pub displays: HashMap<String, InsetOverride>,
}

impl Default for EdgeInsetSettings {
    fn default() -> Self {
        Self {
            detect: true,
            all: InsetOverride::default(),
            displays: HashMap::new(),
        }
    }
}

impl EdgeInsetSettings {
    /// The insets to use for one display. Side by side, the first set value
    /// wins: the display's own override, then the override for every
    /// display, then `detected` (when detection is on), then 0.
    ///
    /// `display` is the backend's name for it, matched without regard to
    /// case; `None` where the backend has no names, which leaves only the
    /// override for every display.
    pub fn resolve(&self, display: Option<&str>, detected: EdgeInsets) -> EdgeInsets {
        let own = display.and_then(|name| {
            self.displays
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, sides)| *sides)
        });
        let detected = if self.detect {
            detected
        } else {
            EdgeInsets::ZERO
        };
        let pick = |side: fn(&InsetOverride) -> Option<u32>, fallback: u32| {
            own.as_ref()
                .and_then(side)
                .or_else(|| side(&self.all))
                .unwrap_or(fallback)
        };
        EdgeInsets {
            left: pick(|sides| sides.left, detected.left),
            top: pick(|sides| sides.top, detected.top),
            right: pick(|sides| sides.right, detected.right),
            bottom: pick(|sides| sides.bottom, detected.bottom),
        }
    }
}

/// Reads `hyprctl monitors -j`: each monitor's `reserved` (left, top, right,
/// bottom), by output name.
pub fn parse_hyprland_reserved(json: &str) -> HashMap<String, EdgeInsets> {
    let Ok(serde_json::Value::Array(monitors)) = serde_json::from_str(json) else {
        return HashMap::new();
    };
    monitors
        .iter()
        .filter_map(|monitor| {
            let name = monitor.get("name")?.as_str()?;
            let sides = monitor.get("reserved")?.as_array()?;
            let side = |i: usize| {
                sides
                    .get(i)
                    .and_then(serde_json::Value::as_i64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(0)
            };
            Some((
                name.to_owned(),
                EdgeInsets {
                    left: side(0),
                    top: side(1),
                    right: side(2),
                    bottom: side(3),
                },
            ))
        })
        .collect()
}

/// The menu bar's share of one display, from the windows macOS reports at
/// the main-menu window level as `(x, y, width, height)` in global display
/// points: one flush with the display's top that spans most of its width
/// reserves its height there. A menu bar that is hidden (auto-hide, a
/// full-screen space) is not on screen and reserves nothing.
pub fn menu_bar_insets(display: DisplayRect, windows: &[(f64, f64, f64, f64)]) -> EdgeInsets {
    let left = f64::from(display.x());
    let right = f64::from(display.right());
    let top = f64::from(display.y());
    let width = f64::from(display.width());
    let height = f64::from(display.height());
    let reserved = windows
        .iter()
        .filter(|&&(x, y, w, h)| {
            [x, y, w, h].iter().all(|v| v.is_finite())
                && (y - top).abs() < 1.0
                && x >= left - 1.0
                && x + w <= right + 1.0
                && w >= width * 0.9
                && h > 0.0
                && h < height / 4.0
        })
        .map(|&(_, _, _, h)| h.ceil() as u32)
        .max()
        .unwrap_or(0);
    EdgeInsets {
        top: reserved,
        ..EdgeInsets::ZERO
    }
}

/// The space a work area leaves out of its monitor, as Windows reports both
/// (`rcWork` inside `rcMonitor`, as left, top, right, bottom), scaled onto
/// `target_size`, the same display's size in the capture backend's own
/// pixels: a process that is not per-monitor DPI aware gets the monitor
/// rectangles scaled while the display list is in physical pixels.
pub fn work_area_insets(
    monitor: (i32, i32, i32, i32),
    work: (i32, i32, i32, i32),
    target_size: (u32, u32),
) -> EdgeInsets {
    let monitor_width = i64::from(monitor.2) - i64::from(monitor.0);
    let monitor_height = i64::from(monitor.3) - i64::from(monitor.1);
    if monitor_width <= 0 || monitor_height <= 0 {
        return EdgeInsets::ZERO;
    }
    let scale_x = f64::from(target_size.0) / monitor_width as f64;
    let scale_y = f64::from(target_size.1) / monitor_height as f64;
    let side = |reserved: i64, scale: f64| -> u32 {
        if reserved <= 0 {
            0
        } else {
            (reserved as f64 * scale).round() as u32
        }
    };
    EdgeInsets {
        left: side(i64::from(work.0) - i64::from(monitor.0), scale_x),
        top: side(i64::from(work.1) - i64::from(monitor.1), scale_y),
        right: side(i64::from(monitor.2) - i64::from(work.2), scale_x),
        bottom: side(i64::from(monitor.3) - i64::from(work.3), scale_y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insets(left: u32, top: u32, right: u32, bottom: u32) -> EdgeInsets {
        EdgeInsets {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn detected_insets_are_used_when_nothing_is_set() {
        let settings = EdgeInsetSettings::default();
        assert_eq!(
            settings.resolve(Some("DP-5"), insets(0, 26, 0, 0)),
            insets(0, 26, 0, 0)
        );
    }

    #[test]
    fn turning_detection_off_leaves_only_what_is_set() {
        let settings = EdgeInsetSettings {
            detect: false,
            all: InsetOverride {
                bottom: Some(48),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            settings.resolve(Some("DP-5"), insets(0, 26, 0, 0)),
            insets(0, 0, 0, 48)
        );
    }

    #[test]
    fn a_display_override_beats_the_global_one_which_beats_detection() {
        let mut displays = HashMap::new();
        displays.insert(
            "dp-6".to_owned(),
            InsetOverride {
                top: Some(0),
                left: Some(40),
                ..Default::default()
            },
        );
        let settings = EdgeInsetSettings {
            detect: true,
            all: InsetOverride {
                top: Some(30),
                right: Some(5),
                ..Default::default()
            },
            displays,
        };
        // Matched without regard to case; its top 0 wins over the global 30,
        // the global right applies, and detection fills the bottom.
        assert_eq!(
            settings.resolve(Some("DP-6"), insets(0, 26, 0, 12)),
            insets(40, 0, 5, 12)
        );
        // Another display gets the global sides over detection.
        assert_eq!(
            settings.resolve(Some("DP-5"), insets(0, 26, 0, 0)),
            insets(0, 30, 5, 0)
        );
        // A backend without display names gets the global sides only.
        assert_eq!(
            settings.resolve(None, EdgeInsets::ZERO),
            insets(0, 30, 5, 0)
        );
    }

    #[test]
    fn hyprland_reserved_areas_are_read_by_output_name() {
        let json = r#"[
            {"name": "DP-5", "reserved": [0, 26, 0, 0]},
            {"name": "DP-6", "reserved": [10, 0, 0, 40]},
            {"name": "odd", "reserved": [-3, 0, 0, 0]},
            {"name": "broken"}
        ]"#;
        let reserved = parse_hyprland_reserved(json);
        assert_eq!(reserved.len(), 3);
        assert_eq!(reserved["DP-5"], insets(0, 26, 0, 0));
        assert_eq!(reserved["DP-6"], insets(10, 0, 0, 40));
        assert_eq!(reserved["odd"], EdgeInsets::ZERO);
        assert!(parse_hyprland_reserved("not json").is_empty());
    }

    #[test]
    fn a_menu_bar_reserves_its_height_on_the_display_it_tops() {
        let main = DisplayRect::new(0, 0, 1728, 1117).expect("rect");
        let external = DisplayRect::new(1728, -200, 2560, 1440).expect("rect");
        let windows = [
            (0.0, 0.0, 1728.0, 37.0),       // the main display's notched menu bar
            (1728.0, -200.0, 2560.0, 24.0), // the external display's
            (1500.0, 0.0, 30.0, 24.0),      // a status item, not a bar
        ];
        assert_eq!(menu_bar_insets(main, &windows), insets(0, 37, 0, 0));
        assert_eq!(menu_bar_insets(external, &windows), insets(0, 24, 0, 0));
        // Hidden (auto-hide or full screen): above the display, so nothing.
        assert_eq!(
            menu_bar_insets(main, &[(0.0, -37.0, 1728.0, 37.0)]),
            EdgeInsets::ZERO
        );
    }

    #[test]
    fn a_work_area_reserves_the_taskbar_scaled_to_the_display_list() {
        // A 48px taskbar at the bottom of a 1920x1080 monitor.
        let monitor = (0, 0, 1920, 1080);
        let work = (0, 0, 1920, 1032);
        assert_eq!(
            work_area_insets(monitor, work, (1920, 1080)),
            insets(0, 0, 0, 48)
        );
        // The same monitor seen scaled by 150% by a DPI-unaware process,
        // against a display list in physical pixels.
        let scaled_monitor = (0, 0, 1280, 720);
        let scaled_work = (0, 0, 1280, 688);
        assert_eq!(
            work_area_insets(scaled_monitor, scaled_work, (1920, 1080)),
            insets(0, 0, 0, 48)
        );
        // A taskbar on the left of a second monitor.
        assert_eq!(
            work_area_insets((1920, 0, 3840, 1080), (1982, 0, 3840, 1080), (1920, 1080)),
            insets(62, 0, 0, 0)
        );
        assert_eq!(
            work_area_insets((0, 0, 0, 0), work, (1920, 1080)),
            EdgeInsets::ZERO
        );
    }
}
