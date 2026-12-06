/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include <cstdint>

#include "nsZenBoostsBackend.h"
#include "ZenLiteRustFFI.h"

#include "nsIXULRuntime.h"
#include "nsPresContext.h"
#include "nsIFrame.h"
#include "nsIContent.h"

#include "mozilla/dom/Document.h"
#include "mozilla/dom/DocumentInlines.h"
#include "mozilla/dom/BrowsingContext.h"
#include "mozilla/dom/Element.h"
#include "mozilla/PseudoStyleType.h"

#include "mozilla/StaticPrefs_zen.h"

// Lower bound applied to inverted channels so that pure white doesn't invert
// all the way to pure black, which makes inverted pages feel too dark.
#define INVERT_CHANNEL_FLOOR() \
  (mozilla::StaticPrefs::zen_boosts_invert_channel_floor_AtStartup())

#if defined(__clang__) || defined(__GNUC__)
#  define ZEN_HOT_FUNCTION __attribute__((hot))
#else
#  define ZEN_HOT_FUNCTION
#endif

namespace zen {

namespace {

/**
 * @brief Precomputes the Oklab values for a given accent color via Rust
 * (`zen_lite_core::boosts_color_filter::precompute_accent`).
 */
ZEN_HOT_FUNCTION
inline static auto zenPrecomputeAccent(nscolor aAccentColor) {
  return zen_lite_precompute_accent(aAccentColor);
}

/**
 * @brief Derives the complementary accent by rotating its hue in the Oklab
 * a/b plane via Rust (`zen_lite_core::boosts_color_filter::rotate_accent`).
 */
ZEN_HOT_FUNCTION
inline static nsZenAccentOklab zenRotateAccent(const nsZenAccentOklab& aBase,
                                               float aRotationDeg) {
  return zen_lite_rotate_accent(aBase, aRotationDeg);
}

/**
 * @brief Small round-robin cache of precomputed accents. Painting several
 * boosted tabs with different accents interleaved would otherwise recompute
 * the Oklab base accent (with cbrt) and the rotated complementary accent on
 * every single color. Keyed by the accent nscolor and the complementary hue
 * rotation. Main-thread only (same threading assumption as the per-color
 * paint path it serves).
 */
struct AccentCacheEntry {
  nscolor accentNS = 0;
  float rotationDeg = 0.0f;
  bool valid = false;
  nsZenAccentOklab accent{};
  nsZenAccentOklab complementary{};
};

static constexpr size_t kAccentCacheSize = 4;
static AccentCacheEntry sAccentCache[kAccentCacheSize];
static size_t sAccentCacheNext = 0;

ZEN_HOT_FUNCTION
static const AccentCacheEntry& GetCachedAccent(nscolor aAccentNS,
                                               float aRotationDeg) {
  for (const auto& entry : sAccentCache) {
    if (entry.valid && entry.accentNS == aAccentNS &&
        entry.rotationDeg == aRotationDeg) {
      return entry;
    }
  }
  AccentCacheEntry& slot = sAccentCache[sAccentCacheNext];
  sAccentCacheNext = (sAccentCacheNext + 1) % kAccentCacheSize;
  slot.accentNS = aAccentNS;
  slot.rotationDeg = aRotationDeg;
  slot.accent = zenPrecomputeAccent(aAccentNS);
  slot.complementary = zenRotateAccent(slot.accent, aRotationDeg);
  slot.valid = true;
  return slot;
}

/**
 * @brief Applies a duotone Oklab color filter via Rust
 * (`zen_lite_core::boosts_color_filter::filter_color_channel`).
 */
[[nodiscard]] ZEN_HOT_FUNCTION static inline nscolor zenFilterColorChannel(
    nscolor aOriginalColor, const nsZenAccentOklab& aAccent,
    const nsZenAccentOklab& aComplementary) {
  return zen_lite_filter_color(aOriginalColor, aAccent, aComplementary);
}

/**
 * @brief Inverts a color with luminance preservation and channel floor via Rust
 * (`zen_lite_core::boosts_color_filter::invert_color_channel`).
 */
ZEN_HOT_FUNCTION
inline static nscolor zenInvertColorChannel(nscolor aColor) {
  return zen_lite_invert_color(aColor, INVERT_CHANNEL_FLOOR());
}

/**
 * @brief Whether the given frame belongs to anonymous content that boosts must
 * not touch (devtools highlighters, screenshots, the boosts overlays
 * themselves, and other native-anonymous UI such as scrollbars). A null frame
 * gives no document to anchor the boost on, so it is treated the same way.
 * Author-facing content that happens to be native-anonymous is not exempt:
 * UA-widget form-control internals (including the text the user types into an
 * input), and pseudo-elements such as ::before/::after/::marker/::placeholder.
 */
ZEN_HOT_FUNCTION
inline static bool IsBoostExemptFrame(const nsIFrame* aFrame) {
  if (!aFrame) {
    return true;
  }
  const nsIContent* content = aFrame->GetContent();
  if (!content || !content->IsInNativeAnonymousSubtree()) {
    return false;
  }
  // Form-control internals (and media controls) live in UA-widget shadow
  // trees; the text typed into an input is author content and should be
  // boosted. Classic native-anonymous UI (scrollbars, devtools) has no
  // containing shadow and falls through to the pseudo-element check below.
  if (content->GetContainingShadow()) {
    return false;
  }
  const nsIContent* root = content->GetClosestNativeAnonymousSubtreeRoot();
  return !root || !root->IsElement() ||
         !mozilla::PseudoStyle::IsPseudoElement(
             root->AsElement()->GetPseudoElementType());
}

/**
 * @brief Retrieves the boost data for the document the given frame belongs to.
 * Resolves from the frame's PresContext -> Document -> top BrowsingContext,
 * which carries the accent/inversion fields.
 */
ZEN_HOT_FUNCTION
inline static void GetZenBoostsDataForFrame(const nsIFrame* aFrame,
                                            ZenBoostData* aData,
                                            float* aComplementaryRotation,
                                            bool* aIsInverted) {
  nsPresContext* presContext = aFrame->PresContext();
  if (!presContext) {
    return;
  }
  // SVG images render in their own document with no BrowsingContext; the host
  // propagates its boost onto the image document's PresContext instead.
  if (presContext->HasZenBoostsOverride()) {
    *aData = presContext->ZenBoostsOverrideAccent();
    *aComplementaryRotation =
        presContext->ZenBoostsOverrideComplementaryRotation();
    *aIsInverted = presContext->ZenBoostsOverrideInverted();
    return;
  }
  const mozilla::dom::BrowsingContext* browsingContext = nullptr;
  if (auto document = presContext->Document()) {
    browsingContext = document->GetBrowsingContext();
  }
  if (!browsingContext) {
    return;
  }
  browsingContext = browsingContext->Top();
  *aData = browsingContext->ZenBoostsData();
  *aComplementaryRotation = browsingContext->ZenBoostsComplementaryRotation();
  *aIsInverted = browsingContext->IsZenBoostsInverted();
}

}  // namespace

#ifdef ENABLE_TESTS
namespace detail {

nsZenAccentOklab PrecomputeAccent(nscolor aAccentColor) {
  return zenPrecomputeAccent(aAccentColor);
}

nsZenAccentOklab RotateAccent(const nsZenAccentOklab& aBase,
                              float aRotationDeg) {
  return zenRotateAccent(aBase, aRotationDeg);
}

nscolor FilterColorChannel(nscolor aOriginalColor,
                           const nsZenAccentOklab& aAccent,
                           const nsZenAccentOklab& aComplementary) {
  return zenFilterColorChannel(aOriginalColor, aAccent, aComplementary);
}

nscolor InvertColorChannel(nscolor aColor) {
  return zenInvertColorChannel(aColor);
}

size_t AccentCacheSize() { return kAccentCacheSize; }

void ResetAccentCache() {
  for (auto& entry : sAccentCache) {
    entry.valid = false;
    entry.accentNS = 0;
    entry.rotationDeg = 0.0f;
  }
  sAccentCacheNext = 0;
}

bool IsAccentCached(nscolor aAccentNS, float aRotationDeg) {
  for (const auto& entry : sAccentCache) {
    if (entry.valid && entry.accentNS == aAccentNS &&
        entry.rotationDeg == aRotationDeg) {
      return true;
    }
  }
  return false;
}

void EnsureCachedAccent(nscolor aAccentNS, float aRotationDeg) {
  (void)GetCachedAccent(aAccentNS, aRotationDeg);
}

}  // namespace detail
#endif  // ENABLE_TESTS

[[nodiscard]] ZEN_HOT_FUNCTION auto nsZenBoostsBackend::ResolveStyleColor(
    nscolor aColor, const nsIFrame* aFrame) -> nscolor {
  if (NS_GET_A(aColor) == 0) {
    // Skip processing fully transparent colors since they won't be visible and
    // we want to avoid unnecessary computations. This also prevents issues with
    // using the alpha channel for contrast information in the accent color.
    return aColor;
  }
  // Boosts are only supported in content, which keeps the browser chrome from
  // being tinted.
  if (!XRE_IsContentProcess() || IsBoostExemptFrame(aFrame)) {
    return aColor;
  }
  ZenBoostData accentNS = 0;
  float complementaryRotation = 0.0f;
  bool invertColors = false;
  GetZenBoostsDataForFrame(aFrame, &accentNS, &complementaryRotation,
                           &invertColors);
  if (accentNS) {
    // Resolve (and cache) the base + complementary accent for this accent and
    // complementary rotation. Apply a filter-like tint:
    // - Preserve the original color's perceived luminance
    // - Map hue/chroma toward the base or complementary accent depending on
    //   the original color's lightness
    // - Keep the original alpha
    const AccentCacheEntry& cached =
        GetCachedAccent(accentNS, complementaryRotation);
    aColor = zenFilterColorChannel(aColor, cached.accent, cached.complementary);
  }
  if (invertColors) {
    aColor = zenInvertColorChannel(aColor);
  }
  return aColor;
}

}  // namespace zen
