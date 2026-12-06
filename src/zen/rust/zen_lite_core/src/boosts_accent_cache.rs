// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Thread-local Oklab accent cache and boost color resolution pipeline ported
//! from `src/zen/boosts/nsZenBoostsColorFilter.cpp`.

#![forbid(unsafe_code)]

use std::cell::RefCell;

use crate::boosts_color_filter::{
    filter_color_channel, invert_color_channel, precompute_accent, rotate_accent, AccentOklab,
};

pub const CACHE_SIZE: usize = 4;

#[derive(Clone, Copy, Default)]
struct AccentCacheSlot {
    accent_ns: u32,
    rotation_deg: f32,
    valid: bool,
    accent: AccentOklab,
    complementary: AccentOklab,
}

struct AccentCache {
    slots: [AccentCacheSlot; CACHE_SIZE],
    next: usize,
}

impl AccentCache {
    const fn new() -> Self {
        Self {
            slots: [AccentCacheSlot {
                accent_ns: 0,
                rotation_deg: 0.0,
                valid: false,
                accent: AccentOklab {
                    accent_ns: 0,
                    acc_l: 0.0,
                    acc_a: 0.0,
                    acc_b: 0.0,
                    contrast_factor: 0.0,
                },
                complementary: AccentOklab {
                    accent_ns: 0,
                    acc_l: 0.0,
                    acc_a: 0.0,
                    acc_b: 0.0,
                    contrast_factor: 0.0,
                },
            }; CACHE_SIZE],
            next: 0,
        }
    }
}

thread_local! {
    static ACCENT_CACHE: RefCell<AccentCache> = const { RefCell::new(AccentCache::new()) };
}

pub const fn cache_size() -> usize {
    CACHE_SIZE
}

pub fn reset_cache() {
    ACCENT_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        for slot in &mut cache.slots {
            slot.valid = false;
            slot.accent_ns = 0;
            slot.rotation_deg = 0.0;
        }
        cache.next = 0;
    });
}

#[allow(clippy::float_cmp)]
pub fn is_cached(accent_ns: u32, rotation_deg: f32) -> bool {
    ACCENT_CACHE.with(|cell| {
        let cache = cell.borrow();
        cache.slots.iter().any(|slot| {
            slot.valid && slot.accent_ns == accent_ns && slot.rotation_deg == rotation_deg
        })
    })
}

/// Look up `(accent, complementary)` in the round-robin thread-local cache, or
/// precompute and evict the oldest slot on miss.
#[allow(clippy::float_cmp)]
pub fn get_or_insert(accent_ns: u32, rotation_deg: f32) -> (AccentOklab, AccentOklab) {
    ACCENT_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        for slot in &cache.slots {
            if slot.valid && slot.accent_ns == accent_ns && slot.rotation_deg == rotation_deg {
                return (slot.accent, slot.complementary);
            }
        }
        let accent = precompute_accent(accent_ns);
        let complementary = rotate_accent(accent, rotation_deg);
        let idx = cache.next;
        cache.next = (idx + 1) % CACHE_SIZE;
        cache.slots[idx] = AccentCacheSlot {
            accent_ns,
            rotation_deg,
            valid: true,
            accent,
            complementary,
        };
        (accent, complementary)
    })
}

/// Resolve a style color through the cached Oklab boost filter and smart inversion.
pub fn resolve_boost_color(
    color: u32,
    accent_ns: u32,
    complementary_rotation: f32,
    invert_colors: bool,
    channel_floor: u32,
) -> u32 {
    if (color >> 24) == 0 {
        return color;
    }
    let mut resolved = color;
    if accent_ns != 0 {
        let (accent, complementary) = get_or_insert(accent_ns, complementary_rotation);
        resolved = filter_color_channel(resolved, accent, complementary);
    }
    if invert_colors {
        resolved = invert_color_channel(resolved, channel_floor);
    }
    resolved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boosts_color_filter::pack_rgba;

    const ACCENT_A: u32 = pack_rgba(80, 120, 200, 200);
    const ACCENT_B: u32 = pack_rgba(200, 80, 80, 200);
    const ACCENT_C: u32 = pack_rgba(80, 200, 120, 200);
    const ACCENT_D: u32 = pack_rgba(200, 200, 80, 200);
    const ACCENT_E: u32 = pack_rgba(120, 80, 200, 200);

    #[test]
    fn size_is_at_least_four() {
        assert!(cache_size() >= 4);
    }

    #[test]
    fn empty_after_reset() {
        reset_cache();
        let _ = get_or_insert(ACCENT_A, 0.0);
        assert!(is_cached(ACCENT_A, 0.0));
        reset_cache();
        assert!(!is_cached(ACCENT_A, 0.0));
    }

    #[test]
    fn same_key_is_cached_after_ensure() {
        reset_cache();
        assert!(!is_cached(ACCENT_A, 0.0));
        let first = get_or_insert(ACCENT_A, 0.0);
        assert!(is_cached(ACCENT_A, 0.0));
        assert_eq!(get_or_insert(ACCENT_A, 0.0), first);
    }

    #[test]
    fn different_rotation_occupies_distinct_entry() {
        reset_cache();
        let _ = get_or_insert(ACCENT_A, 0.0);
        let _ = get_or_insert(ACCENT_A, 90.0);
        assert!(is_cached(ACCENT_A, 0.0));
        assert!(is_cached(ACCENT_A, 90.0));
    }

    #[test]
    fn different_accent_occupies_distinct_entry() {
        reset_cache();
        let _ = get_or_insert(ACCENT_A, 30.0);
        let _ = get_or_insert(ACCENT_B, 30.0);
        assert!(is_cached(ACCENT_A, 30.0));
        assert!(is_cached(ACCENT_B, 30.0));
    }

    #[test]
    fn round_robin_evicts_oldest_entry() {
        reset_cache();
        assert_eq!(cache_size(), 4);

        let _ = get_or_insert(ACCENT_A, 0.0);
        let _ = get_or_insert(ACCENT_B, 0.0);
        let _ = get_or_insert(ACCENT_C, 0.0);
        let _ = get_or_insert(ACCENT_D, 0.0);
        assert!(is_cached(ACCENT_A, 0.0));
        assert!(is_cached(ACCENT_B, 0.0));
        assert!(is_cached(ACCENT_C, 0.0));
        assert!(is_cached(ACCENT_D, 0.0));

        let _ = get_or_insert(ACCENT_E, 0.0);
        assert!(!is_cached(ACCENT_A, 0.0));
        assert!(is_cached(ACCENT_B, 0.0));
        assert!(is_cached(ACCENT_C, 0.0));
        assert!(is_cached(ACCENT_D, 0.0));
        assert!(is_cached(ACCENT_E, 0.0));
    }

    #[test]
    fn repeat_ensure_does_not_churn_the_cache() {
        reset_cache();
        assert_eq!(cache_size(), 4);

        let _ = get_or_insert(ACCENT_A, 0.0);
        let _ = get_or_insert(ACCENT_B, 0.0);
        let _ = get_or_insert(ACCENT_C, 0.0);
        for _ in 0..16 {
            let _ = get_or_insert(ACCENT_A, 0.0);
        }
        assert!(is_cached(ACCENT_A, 0.0));
        assert!(is_cached(ACCENT_B, 0.0));
        assert!(is_cached(ACCENT_C, 0.0));

        let _ = get_or_insert(ACCENT_D, 0.0);
        let _ = get_or_insert(ACCENT_E, 0.0);
        assert!(!is_cached(ACCENT_A, 0.0));
    }

    #[test]
    fn resolve_boost_color_handles_transparent_filter_and_invert() {
        reset_cache();
        let transparent = pack_rgba(50, 90, 140, 0);
        assert_eq!(
            resolve_boost_color(transparent, ACCENT_A, 60.0, true, 15),
            transparent
        );

        let sample = pack_rgba(210, 90, 60, 255);
        assert_eq!(resolve_boost_color(sample, 0, 0.0, false, 15), sample);

        let (accent, comp) = get_or_insert(ACCENT_A, 60.0);
        let expected_filtered = filter_color_channel(sample, accent, comp);
        assert_eq!(
            resolve_boost_color(sample, ACCENT_A, 60.0, false, 15),
            expected_filtered
        );
        assert_eq!(
            resolve_boost_color(sample, ACCENT_A, 60.0, true, 15),
            invert_color_channel(expected_filtered, 15)
        );
        assert_eq!(
            resolve_boost_color(sample, 0, 60.0, true, 15),
            invert_color_channel(sample, 15)
        );
    }
}
