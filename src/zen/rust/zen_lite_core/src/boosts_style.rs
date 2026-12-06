// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Boost HSL-to-RGB accent packing and hue extraction ported from
//! `src/zen/boosts/nsZenBoostsStyle.cpp`.

#![forbid(unsafe_code)]

use crate::boosts_color_filter::{pack_rgba, unpack_rgba};

/// Helper of `hsl_to_rgb`, resolving one channel.
#[inline]
pub fn hue_to_channel(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 0.5 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

#[inline]
pub fn unit_to_byte(value: f32) -> u8 {
    (value * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}

/// Convert an HSL color (`hue` in turns, `saturation` & `lightness` in `[0, 1]`)
/// into an opaque `nscolor` (`0xAABBGGRR`).
pub fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> u32 {
    if saturation == 0.0 {
        let gray = unit_to_byte(lightness);
        return pack_rgba(gray, gray, gray, 255);
    }
    let q = if lightness < 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness + saturation - lightness * saturation
    };
    let p = 2.0 * lightness - q;
    pack_rgba(
        unit_to_byte(hue_to_channel(p, q, hue + 1.0 / 3.0)),
        unit_to_byte(hue_to_channel(p, q, hue)),
        unit_to_byte(hue_to_channel(p, q, hue - 1.0 / 3.0)),
        255,
    )
}

/// Build the packed accent color of a boost from hue (degrees) and editor controls.
pub fn build_accent_color(hue_deg: f32, saturation: f32, brightness: f32, contrast: f32) -> u32 {
    let rgb = hsl_to_rgb(hue_deg / 360.0, 1.0 - saturation, 0.1 + 0.9 * brightness);
    let (r, g, b, _) = unpack_rgba(rgb);
    let strength = ((1.0 - contrast) * 255.0).clamp(0.0, 255.0) as u8;
    pack_rgba(r, g, b, strength)
}

/// Return the hue of an `nscolor` in degrees, or `0.0` for achromatic colors.
pub fn hue_of_color(color: u32) -> f32 {
    let (r_byte, g_byte, b_byte, _) = unpack_rgba(color);
    let r = f32::from(r_byte) / 255.0;
    let g = f32::from(g_byte) / 255.0;
    let b = f32::from(b_byte) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    if delta == 0.0 {
        return 0.0;
    }
    #[allow(clippy::float_cmp)]
    let sextant = if max == r {
        ((g - b) / delta) % 6.0
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    sextant * 60.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_packs_color_and_strength() {
        assert_eq!(
            build_accent_color(0.0, 0.0, 4.0 / 9.0, 0.75),
            pack_rgba(255, 0, 0, 63)
        );
        assert_eq!(
            build_accent_color(120.0, 0.0, 4.0 / 9.0, 0.75),
            pack_rgba(0, 255, 0, 63)
        );
        assert_eq!(
            build_accent_color(240.0, 0.0, 4.0 / 9.0, 0.75),
            pack_rgba(0, 0, 255, 63)
        );
    }

    #[test]
    fn desaturated_accent_is_gray() {
        assert_eq!(
            build_accent_color(200.0, 1.0, 1.0, 0.0),
            pack_rgba(255, 255, 255, 255)
        );
    }

    #[test]
    fn hue_of_color_matches_reference() {
        assert!((hue_of_color(pack_rgba(255, 0, 0, 255)) - 0.0).abs() < 1e-6);
        assert!((hue_of_color(pack_rgba(0, 255, 0, 255)) - 120.0).abs() < 1e-6);
        assert!((hue_of_color(pack_rgba(0, 0, 255, 255)) - 240.0).abs() < 1e-6);
        assert!((hue_of_color(pack_rgba(128, 128, 128, 255)) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn negative_and_wrapped_hues_match_cpp_fmod() {
        // Red-heavy purple has g < b, producing negative sextant under fmod/rem.
        let mag_ish = pack_rgba(255, 0, 128, 255);
        let h = hue_of_color(mag_ish);
        assert!(h < 0.0 && h > -60.0);
        let rebuilt = build_accent_color(h, 0.0, 4.0 / 9.0, 0.0);
        let (r, g, b, a) = unpack_rgba(rebuilt);
        assert_eq!((r, g, a), (255, 0, 255));
        assert!((i16::from(b) - 128).abs() <= 1);

        // Hue > 360 wraps cleanly through hue_to_channel (> 1.0 -> - 1.0).
        assert_eq!(
            build_accent_color(360.0, 0.0, 4.0 / 9.0, 0.0),
            build_accent_color(0.0, 0.0, 4.0 / 9.0, 0.0)
        );
    }
}
