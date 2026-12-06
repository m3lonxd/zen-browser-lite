// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Compact-mode mouse edge tracking geometry ported from
//! `src/zen/compact-mode/ZenMouseTracker.cpp`.

#![forbid(unsafe_code)]

pub const EDGE_LEFT: u8 = 0;
pub const EDGE_RIGHT: u8 = 1;
pub const EDGE_TOP: u8 = 2;
pub const EDGE_BOTTOM: u8 = 3;

/// Whether the pointer stays inside the window client box or within
/// `max_edge_offset * default_scale` outside the tracked screen edge.
#[allow(clippy::too_many_arguments)]
pub fn is_pointer_within_bounds(
    point_x: f32,
    point_y: f32,
    desktop_to_device_scale: f32,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    edge: u8,
    max_edge_offset: f32,
    default_scale: f32,
) -> bool {
    let x = point_x * desktop_to_device_scale;
    let y = point_y * desktop_to_device_scale;

    let right = left + width;
    let bottom = top + height;

    if x >= left && x <= right && y >= top && y <= bottom {
        return true;
    }

    let max_offset = max_edge_offset * default_scale;
    match edge {
        EDGE_LEFT => x >= left - max_offset && x < left && y >= top && y <= bottom,
        EDGE_RIGHT => x > right && x <= right + max_offset && y >= top && y <= bottom,
        EDGE_TOP => y >= top - max_offset && y < top && x >= left && x <= right,
        EDGE_BOTTOM => y > bottom && y <= bottom + max_offset && x >= left && x <= right,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_window_always_true() {
        for edge in [EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, EDGE_BOTTOM, 99] {
            assert!(is_pointer_within_bounds(
                500.0, 400.0, 1.0, 100.0, 100.0, 1200.0, 800.0, edge, 20.0, 1.0
            ));
        }
        // Client rectangle edges are inclusive.
        assert!(is_pointer_within_bounds(
            100.0, 100.0, 1.0, 100.0, 100.0, 1200.0, 800.0, EDGE_LEFT, 0.0, 1.0
        ));
        assert!(is_pointer_within_bounds(
            1300.0, 900.0, 1.0, 100.0, 100.0, 1200.0, 800.0, EDGE_RIGHT, 0.0, 1.0
        ));
    }

    #[test]
    fn left_and_right_edge_offsets() {
        // Window is x in [100, 1100], y in [200, 900]; max_offset = 24
        assert!(is_pointer_within_bounds(
            76.0, 500.0, 1.0, 100.0, 200.0, 1000.0, 700.0, EDGE_LEFT, 24.0, 1.0
        ));
        assert!(!is_pointer_within_bounds(
            75.9, 500.0, 1.0, 100.0, 200.0, 1000.0, 700.0, EDGE_LEFT, 24.0, 1.0
        ));
        // Wrong vertical span on left edge
        assert!(!is_pointer_within_bounds(
            85.0, 199.0, 1.0, 100.0, 200.0, 1000.0, 700.0, EDGE_LEFT, 24.0, 1.0
        ));

        assert!(is_pointer_within_bounds(
            1124.0, 500.0, 1.0, 100.0, 200.0, 1000.0, 700.0, EDGE_RIGHT, 24.0, 1.0
        ));
        assert!(!is_pointer_within_bounds(
            1124.1, 500.0, 1.0, 100.0, 200.0, 1000.0, 700.0, EDGE_RIGHT, 24.0, 1.0
        ));
    }

    #[test]
    fn top_and_bottom_edge_with_hidpi_scale() {
        // Device box x in [200, 2200], y in [200, 1800]; desktop->device = 2.0, default_scale = 2.0
        // max_offset in device px = 15 * 2 = 30
        assert!(is_pointer_within_bounds(
            500.0, 85.0, 2.0, 200.0, 200.0, 2000.0, 1600.0, EDGE_TOP, 15.0, 2.0
        )); // y_dev = 170 >= 200 - 30
        assert!(!is_pointer_within_bounds(
            500.0, 84.0, 2.0, 200.0, 200.0, 2000.0, 1600.0, EDGE_TOP, 15.0, 2.0
        )); // y_dev = 168 < 170

        assert!(is_pointer_within_bounds(
            500.0,
            915.0,
            2.0,
            200.0,
            200.0,
            2000.0,
            1600.0,
            EDGE_BOTTOM,
            15.0,
            2.0
        )); // y_dev = 1830 <= 1830
        assert!(!is_pointer_within_bounds(
            500.0,
            916.0,
            2.0,
            200.0,
            200.0,
            2000.0,
            1600.0,
            EDGE_BOTTOM,
            15.0,
            2.0
        ));
    }

    #[test]
    fn unknown_edge_outside_window_returns_false() {
        assert!(!is_pointer_within_bounds(
            95.0, 300.0, 1.0, 100.0, 200.0, 1000.0, 700.0, 4, 24.0, 1.0
        ));
    }
}
