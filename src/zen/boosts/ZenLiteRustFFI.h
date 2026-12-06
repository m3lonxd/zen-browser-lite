/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_ZenLiteRustFFI_h_
#define mozilla_ZenLiteRustFFI_h_

#include <cstddef>
#include <cstdint>
#include <type_traits>

#include "nsZenBoostsBackend.h"

static_assert(
    std::is_standard_layout_v<zen::nsZenAccentOklab> &&
        std::is_trivially_copyable_v<zen::nsZenAccentOklab>,
    "zen::nsZenAccentOklab must be C ABI compatible across Linux, Windows MSVC, and macOS");

static_assert(
    sizeof(zen::nsZenAccentOklab) == 20,
    "zen::nsZenAccentOklab must match zen_lite_core::AccentOklab size");
static_assert(
    alignof(zen::nsZenAccentOklab) == 4,
    "zen::nsZenAccentOklab must match zen_lite_core::AccentOklab align");
static_assert(offsetof(zen::nsZenAccentOklab, accentNS) == 0 &&
                  offsetof(zen::nsZenAccentOklab, accL) == 4 &&
                  offsetof(zen::nsZenAccentOklab, accA) == 8 &&
                  offsetof(zen::nsZenAccentOklab, accB) == 12 &&
                  offsetof(zen::nsZenAccentOklab, contrastFactor) == 16,
              "zen::nsZenAccentOklab layout must match #[repr(C)] AccentOklab");

extern "C" {
zen::nsZenAccentOklab zen_lite_precompute_accent(nscolor aAccentColor);
zen::nsZenAccentOklab zen_lite_rotate_accent(zen::nsZenAccentOklab aBase,
                                             float aRotationDeg);
nscolor zen_lite_filter_color(nscolor aOriginalColor,
                              zen::nsZenAccentOklab aAccent,
                              zen::nsZenAccentOklab aComplementary);
nscolor zen_lite_invert_color(nscolor aColor, uint32_t aChannelFloor);
nscolor zen_lite_resolve_boost_color(nscolor aColor, nscolor aAccentNS,
                                     float aComplementaryRotation,
                                     bool aInvertColors,
                                     uint32_t aChannelFloor);
size_t zen_lite_accent_cache_size();
void zen_lite_accent_cache_reset();
bool zen_lite_accent_cache_contains(nscolor aAccentNS, float aRotationDeg);
void zen_lite_accent_cache_ensure(nscolor aAccentNS, float aRotationDeg);
nscolor zen_lite_build_accent_color(float aHueDeg, float aSaturation,
                                    float aBrightness, float aContrast);
float zen_lite_hue_of_color(nscolor aColor);
}

#endif  // mozilla_ZenLiteRustFFI_h_
