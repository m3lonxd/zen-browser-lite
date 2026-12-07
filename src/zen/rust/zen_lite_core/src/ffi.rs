// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Value-only `extern "C"` FFI exports for Gecko (`libxul`).

#![deny(unsafe_code)]

use crate::boosts_accent_cache::{
    cache_size, get_or_insert, is_cached, reset_cache, resolve_boost_color,
};
use crate::boosts_color_filter::{
    filter_color_channel, invert_color_channel, precompute_accent, rotate_accent, AccentOklab,
};
use crate::boosts_style::{build_accent_color, hue_of_color};
use crate::mouse_bounds::is_pointer_within_bounds;
use crate::tab_unloader::{
    effective_idle_threshold_ms, memory_pressure_level, read_browser_tree_memory_kb,
    read_self_memory_kb, should_minimize_memory, should_unload_for_budget, should_unload_tab,
};

// `#[allow(unsafe_code)]` is needed in rustc 1.95 solely for `#[no_mangle]`;
// function bodies contain zero `unsafe` blocks.

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_precompute_accent(accent_color: u32) -> AccentOklab {
    precompute_accent(accent_color)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_rotate_accent(base: AccentOklab, rotation_deg: f32) -> AccentOklab {
    rotate_accent(base, rotation_deg)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_filter_color(
    original_color: u32,
    accent: AccentOklab,
    complementary: AccentOklab,
) -> u32 {
    filter_color_channel(original_color, accent, complementary)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_invert_color(color: u32, channel_floor: u32) -> u32 {
    invert_color_channel(color, channel_floor)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_resolve_boost_color(
    color: u32,
    accent_ns: u32,
    complementary_rotation: f32,
    invert_colors: bool,
    channel_floor: u32,
) -> u32 {
    resolve_boost_color(
        color,
        accent_ns,
        complementary_rotation,
        invert_colors,
        channel_floor,
    )
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_accent_cache_size() -> usize {
    cache_size()
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_accent_cache_reset() {
    reset_cache();
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_accent_cache_contains(accent_ns: u32, rotation_deg: f32) -> bool {
    is_cached(accent_ns, rotation_deg)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_accent_cache_ensure(accent_ns: u32, rotation_deg: f32) {
    let _ = get_or_insert(accent_ns, rotation_deg);
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_build_accent_color(
    hue_deg: f32,
    saturation: f32,
    brightness: f32,
    contrast: f32,
) -> u32 {
    build_accent_color(hue_deg, saturation, brightness, contrast)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_hue_of_color(color: u32) -> f32 {
    hue_of_color(color)
}

#[allow(unsafe_code)]
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn zen_lite_is_pointer_within_bounds(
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
    is_pointer_within_bounds(
        point_x,
        point_y,
        desktop_to_device_scale,
        left,
        top,
        width,
        height,
        edge,
        max_edge_offset,
        default_scale,
    )
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_should_unload_tab(
    flags: u32,
    idle_ms: u64,
    threshold_ms: u64,
    include_pinned: bool,
) -> bool {
    should_unload_tab(flags, idle_ms, threshold_ms, include_pinned)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_get_process_pss_kb() -> u64 {
    read_self_memory_kb().pss_kb
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_get_process_rss_kb() -> u64 {
    read_self_memory_kb().rss_kb
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_get_tree_pss_kb() -> u64 {
    let m = read_browser_tree_memory_kb();
    m.pss_kb.saturating_add(m.swap_pss_kb)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_memory_pressure_level(
    total_kb: u64,
    soft_budget_kb: u64,
    hard_budget_kb: u64,
) -> u8 {
    memory_pressure_level(total_kb, soft_budget_kb, hard_budget_kb)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_effective_idle_threshold_ms(
    base_threshold_ms: u64,
    total_kb: u64,
    soft_budget_kb: u64,
    hard_budget_kb: u64,
) -> u64 {
    effective_idle_threshold_ms(base_threshold_ms, total_kb, soft_budget_kb, hard_budget_kb)
}

#[allow(unsafe_code)]
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn zen_lite_should_unload_for_budget(
    flags: u32,
    idle_ms: u64,
    min_idle_ms: u64,
    include_pinned: bool,
    live_eligible_count: u32,
    max_live_tabs: u32,
    pressure_level: u8,
) -> bool {
    should_unload_for_budget(
        flags,
        idle_ms,
        min_idle_ms,
        include_pinned,
        live_eligible_count,
        max_live_tabs,
        pressure_level,
    )
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn zen_lite_should_minimize_memory(
    discarded_count: u32,
    pressure_level: u8,
    elapsed_since_last_ms: u64,
    cooldown_ms: u64,
) -> bool {
    should_minimize_memory(
        discarded_count,
        pressure_level,
        elapsed_since_last_ms,
        cooldown_ms,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn color_ffi_matches_cpp_layout_and_reference_colors() {
        assert_eq!(size_of::<AccentOklab>(), 20);
        assert_eq!(align_of::<AccentOklab>(), 4);
        assert_eq!(offset_of!(AccentOklab, accent_ns), 0);
        assert_eq!(offset_of!(AccentOklab, acc_l), 4);
        assert_eq!(offset_of!(AccentOklab, acc_a), 8);
        assert_eq!(offset_of!(AccentOklab, acc_b), 12);
        assert_eq!(offset_of!(AccentOklab, contrast_factor), 16);

        let accent = zen_lite_precompute_accent(0xc828_50ff);
        let complementary = zen_lite_rotate_accent(accent, 120.0);
        // Original Zen C++ outputs with a floor of 15 (nscolor = 0xAABBGGRR).
        for (color, filtered, inverted) in [
            (0x001e_140a, 0x001e_140a, 0x001e_140a),
            (0x4da0_8c78, 0x4d4c_a82e, 0x4d8e_7b68),
            (0xff00_0000, 0xff00_004c, 0xffff_ffff),
            (0xffff_ffff, 0xffbc_ff53, 0xff0f_0f0f),
            (0xff3c_5ad2, 0xff2e_9c67, 0xff39_55c6),
        ] {
            assert_eq!(
                zen_lite_filter_color(color, accent, complementary),
                filtered
            );
            assert_eq!(zen_lite_invert_color(color, 15), inverted);
        }
    }

    #[test]
    fn cache_style_bounds_and_unloader_ffi_exports_work() {
        zen_lite_accent_cache_reset();
        assert_eq!(zen_lite_accent_cache_size(), 4);
        assert!(!zen_lite_accent_cache_contains(0xc828_50ff, 120.0));
        zen_lite_accent_cache_ensure(0xc828_50ff, 120.0);
        assert!(zen_lite_accent_cache_contains(0xc828_50ff, 120.0));

        assert_eq!(
            zen_lite_resolve_boost_color(0xffff_ffff, 0xc828_50ff, 120.0, true, 15),
            zen_lite_invert_color(0xffbc_ff53, 15)
        );
        assert_eq!(
            zen_lite_build_accent_color(120.0, 0.0, 4.0 / 9.0, 0.75),
            0x3f00_ff00
        );
        assert!((zen_lite_hue_of_color(0xff00_ff00) - 120.0).abs() < 1e-6);

        assert!(zen_lite_is_pointer_within_bounds(
            85.0, 300.0, 1.0, 100.0, 200.0, 800.0, 600.0, 0, 20.0, 1.0
        ));
        assert!(!zen_lite_is_pointer_within_bounds(
            79.0, 300.0, 1.0, 100.0, 200.0, 800.0, 600.0, 0, 20.0, 1.0
        ));

        assert!(zen_lite_should_unload_tab(0, 600_000, 600_000, false));
        assert!(!zen_lite_should_unload_tab(1 << 12, 600_000, 600_000, true));
        assert!(!zen_lite_should_unload_tab(1 << 13, 600_000, 600_000, true));
        let _ = zen_lite_get_process_pss_kb();
        let _ = zen_lite_get_process_rss_kb();
        let _ = zen_lite_get_tree_pss_kb();
        assert_eq!(
            zen_lite_memory_pressure_level(700_000, 650_000, 1_000_000),
            1
        );
        assert_eq!(
            zen_lite_effective_idle_threshold_ms(300_000, 1_000_000, 650_000, 1_000_000),
            30_000
        );
        assert!(zen_lite_should_unload_for_budget(
            0, 30_000, 30_000, false, 5, 4, 0
        ));
        assert!(zen_lite_should_minimize_memory(1, 0, 120_000, 120_000));
    }
}
