// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Value-only `extern "C"` FFI exports for Gecko (`libxul`).

#![deny(unsafe_code)]

use crate::boosts_color_filter::{
    filter_color_channel, invert_color_channel, precompute_accent, rotate_accent, AccentOklab,
};
use crate::tab_unloader::{read_self_memory_kb, should_unload_tab};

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
}
