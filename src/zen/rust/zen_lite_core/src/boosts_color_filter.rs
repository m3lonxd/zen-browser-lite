// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Pure Rust Oklab boosts color filter ported from `src/zen/boosts/nsZenBoostsColorFilter.cpp`.

#![forbid(unsafe_code)]

use std::sync::OnceLock;

// Preserve the original C++ coefficients' f32 values at rounding boundaries.
#[allow(clippy::excessive_precision)]
const LMS_M_BLUE: f32 = 0.107_396_956_6;
#[allow(clippy::excessive_precision)]
const GREEN_FROM_S: f32 = 0.341_319_396_5;

/// ABI-compatible counterpart of `zen::nsZenAccentOklab` (`nsZenBoostsBackend.h`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AccentOklab {
    pub accent_ns: u32,
    pub acc_l: f32,
    pub acc_a: f32,
    pub acc_b: f32,
    pub contrast_factor: f32,
}

#[inline]
pub const fn pack_rgba(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((a as u32) << 24) | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
}

#[inline]
pub const fn unpack_rgba(color: u32) -> (u8, u8, u8, u8) {
    (
        (color & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        ((color >> 16) & 0xff) as u8,
        ((color >> 24) & 0xff) as u8,
    )
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c * (1.0 / 12.92)
    } else {
        ((c + 0.055) * (1.0 / 1.055)).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.max(0.0);
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
fn fast_cbrt(x: f32) -> f32 {
    if x == 0.0 {
        return 0.0;
    }
    let a = x.abs();
    let i = a.to_bits() / 3 + 0x2a50_4a2e;
    let mut y = f32::from_bits(i);
    y = (2.0 * y + a / (y * y)) * (1.0 / 3.0);
    y = (2.0 * y + a / (y * y)) * (1.0 / 3.0);
    if x < 0.0 {
        -y
    } else {
        y
    }
}

fn srgb_linear_table() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0.0f32; 256];
        let mut i = 0;
        while i < 256 {
            table[i] = srgb_to_linear(i as f32 * (1.0 / 255.0));
            i += 1;
        }
        table
    })
}

#[inline]
fn srgb_to_linear8(channel: u8) -> f32 {
    srgb_linear_table()[channel as usize]
}

#[inline]
fn linear_rgb_to_oklab(lr: f32, lg: f32, lb: f32) -> (f32, f32, f32) {
    let l_ = fast_cbrt(0.412_221_46 * lr + 0.536_332_55 * lg + 0.051_445_995 * lb);
    let m_ = fast_cbrt(0.211_903_5 * lr + 0.680_699_5 * lg + LMS_M_BLUE * lb);
    let s_ = fast_cbrt(0.088_302_46 * lr + 0.281_718_85 * lg + 0.629_978_7 * lb);

    let l = 0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_;
    let a = 1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_;
    let b = 0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_;
    (l, a, b)
}

/// Precompute Oklab coordinates and contrast factor for an accent `nscolor`.
pub fn precompute_accent(accent_color: u32) -> AccentOklab {
    let (r, g, b, contrast) = unpack_rgba(accent_color);
    let (acc_l, acc_a, acc_b) =
        linear_rgb_to_oklab(srgb_to_linear8(r), srgb_to_linear8(g), srgb_to_linear8(b));
    AccentOklab {
        accent_ns: accent_color,
        acc_l,
        acc_a,
        acc_b,
        contrast_factor: contrast as f32 * (1.0 / 255.0),
    }
}

/// Rotate the accent hue in the Oklab a/b plane by `rotation_deg`.
pub fn rotate_accent(base: AccentOklab, rotation_deg: f32) -> AccentOklab {
    let angle = rotation_deg.to_radians();
    let (sin_r, cos_r) = angle.sin_cos();
    AccentOklab {
        accent_ns: base.accent_ns,
        acc_l: base.acc_l,
        acc_a: base.acc_a * cos_r - base.acc_b * sin_r,
        acc_b: base.acc_a * sin_r + base.acc_b * cos_r,
        contrast_factor: base.contrast_factor,
    }
}

/// Apply Zen Boosts duotone Oklab tint while preserving original alpha.
pub fn filter_color_channel(
    original_color: u32,
    accent: AccentOklab,
    complementary: AccentOklab,
) -> u32 {
    let (r, g, b, orig_alpha) = unpack_rgba(original_color);
    if orig_alpha == 0 {
        return original_color;
    }

    let contrast = (accent.accent_ns >> 24) & 0xff;
    let blend_factor = contrast as f32 * (1.0 / 255.0);

    let (orig_l, orig_a, orig_b) =
        linear_rgb_to_oklab(srgb_to_linear8(r), srgb_to_linear8(g), srgb_to_linear8(b));

    const PIVOT: f32 = 0.5;
    let half_width = (0.5 - blend_factor * 0.45).clamp(0.05, 0.5);
    let mut t = ((orig_l - (PIVOT - half_width)) / (2.0 * half_width)).clamp(0.0, 1.0);
    t = t * t * (3.0 - 2.0 * t);

    let sel_a = accent.acc_a + (complementary.acc_a - accent.acc_a) * t;
    let sel_b = accent.acc_b + (complementary.acc_b - accent.acc_b) * t;
    let sel_l = accent.acc_l + (complementary.acc_l - accent.acc_l) * t;
    let sel_contrast =
        accent.contrast_factor + (complementary.contrast_factor - accent.contrast_factor) * t;

    let b_a = orig_a + (sel_a - orig_a) * blend_factor;
    let b_b = orig_b + (sel_b - orig_b) * blend_factor;

    let lum_delta = sel_l - orig_l;
    let f_l = orig_l + lum_delta * (blend_factor * sel_contrast * 0.5);

    let rot_angle = (if lum_delta > 0.0 { -1.0 } else { 1.0 }) * blend_factor * sel_contrast * 0.25;
    let (sin_r, cos_r) = rot_angle.sin_cos();
    let f_a = b_a * cos_r - b_b * sin_r;
    let f_b = b_a * sin_r + b_b * cos_r;

    let fl_ = f_l + 0.396_337_77 * f_a + 0.215_803_75 * f_b;
    let fm_ = f_l - 0.105_561_346 * f_a - 0.063_854_17 * f_b;
    let fs_ = f_l - 0.089_484_18 * f_a - 1.291_485_5 * f_b;

    let fl = fl_ * fl_ * fl_;
    let fm = fm_ * fm_ * fm_;
    let fs = fs_ * fs_ * fs_;

    let r_f = 4.076_741_7 * fl - 3.307_711_6 * fm + 0.230_969_93 * fs;
    let g_f = -1.268_438 * fl + 2.609_757_4 * fm - GREEN_FROM_S * fs;
    let b_f = -0.004_196_086_3 * fl - 0.703_418_6 * fm + 1.707_614_7 * fs;

    let to_u8 = |lin: f32| -> u8 { (linear_to_srgb(lin) * 255.0 + 0.5).clamp(0.0, 255.0) as u8 };

    pack_rgba(to_u8(r_f), to_u8(g_f), to_u8(b_f), orig_alpha)
}

/// Invert RGB channels while preserving luminance and lifting dark inversions off pure black.
pub fn invert_color_channel(color: u32, channel_floor: u32) -> u32 {
    let (r, g, b, a) = unpack_rgba(color);
    if a == 0 {
        return color;
    }

    let r_inv = 255 - u32::from(r);
    let g_inv = 255 - u32::from(g);
    let b_inv = 255 - u32::from(b);

    let max = r_inv.max(g_inv).max(b_inv);
    let min = r_inv.min(g_inv).min(b_inv);
    let sum = max + min;

    let r_shifted = sum - r_inv;
    let g_shifted = sum - g_inv;
    let b_shifted = sum - b_inv;

    let luma = (r_shifted * 54 + g_shifted * 183 + b_shifted * 19) >> 8;
    if luma > 127 {
        return pack_rgba(r_shifted as u8, g_shifted as u8, b_shifted as u8, a);
    }

    let floor = channel_floor.min(255);
    let range = 255 - floor;
    let lift = |c: u32| -> u8 { (floor + (c * range) / 255) as u8 };
    pack_rgba(lift(r_shifted), lift(g_shifted), lift(b_shifted), a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::excessive_precision)]
    fn preserves_cpp_matrix_coefficients() {
        assert_eq!(LMS_M_BLUE.to_bits(), 0.1073969566_f32.to_bits());
        assert_eq!(GREEN_FROM_S.to_bits(), 0.3413193965_f32.to_bits());
    }

    #[test]
    fn preserves_alpha() {
        let accent = precompute_accent(pack_rgba(255, 80, 40, 200));
        let comp = rotate_accent(accent, 0.0);
        let input = pack_rgba(120, 140, 160, 77);
        let out = filter_color_channel(input, accent, comp);
        assert_eq!(unpack_rgba(out).3, 77);
    }

    #[test]
    fn transparent_passthrough() {
        let accent = precompute_accent(pack_rgba(255, 80, 40, 255));
        let comp = rotate_accent(accent, 120.0);
        let input = pack_rgba(10, 20, 30, 0);
        assert_eq!(filter_color_channel(input, accent, comp), input);
        assert_eq!(invert_color_channel(input, 20), input);
    }

    #[test]
    fn deterministic() {
        let accent = precompute_accent(pack_rgba(40, 120, 240, 180));
        let comp = rotate_accent(accent, 90.0);
        let input = pack_rgba(210, 90, 60, 255);
        assert_eq!(
            filter_color_channel(input, accent, comp),
            filter_color_channel(input, accent, comp)
        );
    }

    #[test]
    fn zero_contrast_is_near_identity() {
        let accent = precompute_accent(pack_rgba(255, 0, 0, 0));
        let comp = rotate_accent(accent, 180.0);
        for (r, g, b) in [(0, 0, 0), (255, 255, 255), (37, 149, 221), (128, 128, 128)] {
            let input = pack_rgba(r, g, b, 255);
            let out = filter_color_channel(input, accent, comp);
            let (or, og, ob, oa) = unpack_rgba(out);
            assert!((i16::from(or) - i16::from(r)).abs() <= 1);
            assert!((i16::from(og) - i16::from(g)).abs() <= 1);
            assert!((i16::from(ob) - i16::from(b)).abs() <= 1);
            assert_eq!(oa, 255);
        }
    }

    #[test]
    fn strong_accent_actually_tints() {
        let accent = precompute_accent(pack_rgba(255, 40, 40, 255));
        let comp = rotate_accent(accent, 0.0);
        let input = pack_rgba(180, 180, 180, 255);
        let out = filter_color_channel(input, accent, comp);
        let (or, og, ob, _) = unpack_rgba(out);
        assert!(or > og && or > ob);
    }

    #[test]
    fn invert_preserves_alpha_and_lifts_floor() {
        let white = pack_rgba(255, 255, 255, 123);
        let (r, g, b, a) = unpack_rgba(invert_color_channel(white, 24));
        assert_eq!((r, g, b, a), (24, 24, 24, 123));

        let black = pack_rgba(0, 0, 0, 200);
        let (r, g, b, a) = unpack_rgba(invert_color_channel(black, 24));
        assert_eq!((r, g, b, a), (255, 255, 255, 200));
    }

    #[test]
    fn rotate_accent_180_negates_ab() {
        let base = precompute_accent(pack_rgba(240, 60, 40, 200));
        let rot = rotate_accent(base, 180.0);
        assert!((rot.acc_l - base.acc_l).abs() < 1e-6);
        assert!((rot.acc_a + base.acc_a).abs() < 1e-5);
        assert!((rot.acc_b + base.acc_b).abs() < 1e-5);
        assert!((rot.contrast_factor - base.contrast_factor).abs() < 1e-6);
    }
}
