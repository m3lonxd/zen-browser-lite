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
bool zen_lite_is_pointer_within_bounds(float aPointX, float aPointY,
                                       float aDesktopToDeviceScale, float aLeft,
                                       float aTop, float aWidth, float aHeight,
                                       uint8_t aEdge, float aMaxEdgeOffset,
                                       float aDefaultScale);
}

#endif  // mozilla_ZenLiteRuntimeFFI_h_
