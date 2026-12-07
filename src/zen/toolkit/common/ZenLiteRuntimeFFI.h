/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_ZenLiteRuntimeFFI_h_
#define mozilla_ZenLiteRuntimeFFI_h_

#include <cstdint>

extern "C" {
bool zen_lite_should_unload_tab(uint32_t aFlags, uint64_t aIdleMs,
                                uint64_t aThresholdMs, bool aIncludePinned);
uint64_t zen_lite_get_process_pss_kb();
uint64_t zen_lite_get_process_rss_kb();
uint64_t zen_lite_get_tree_pss_kb();
uint8_t zen_lite_memory_pressure_level(uint64_t aTotalKb, uint64_t aSoftBudgetKb,
                                       uint64_t aHardBudgetKb);
uint64_t zen_lite_effective_idle_threshold_ms(uint64_t aBaseThresholdMs,
                                              uint64_t aTotalKb,
                                              uint64_t aSoftBudgetKb,
                                              uint64_t aHardBudgetKb);
bool zen_lite_should_unload_for_budget(uint32_t aFlags, uint64_t aIdleMs,
                                      uint64_t aMinIdleMs, bool aIncludePinned,
                                      uint32_t aLiveEligibleCount,
                                      uint32_t aMaxLiveTabs,
                                      uint8_t aPressureLevel);
bool zen_lite_should_minimize_memory(uint32_t aDiscardedCount,
                                     uint8_t aPressureLevel,
                                     uint64_t aElapsedSinceLastMs,
                                     uint64_t aCooldownMs);
bool zen_lite_is_pointer_within_bounds(float aPointX, float aPointY,
                                       float aDesktopToDeviceScale, float aLeft,
                                       float aTop, float aWidth, float aHeight,
                                       uint8_t aEdge, float aMaxEdgeOffset,
                                       float aDefaultScale);
}

#endif  // mozilla_ZenLiteRuntimeFFI_h_
