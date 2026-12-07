/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "ZenCommonUtils.h"
#include "ZenLiteRuntimeFFI.h"
#include "ZenShareInternal.h"

#include "nsGlobalWindowOuter.h"
#include "nsQueryObject.h"
#include "nsIWindowMediator.h"
#include "nsServiceManagerUtils.h"
#include "nsISharePicker.h"

#include "mozilla/StaticPrefs_zen.h"

#if defined(XP_WIN)
#  include "mozilla/WindowsVersion.h"
#endif

#include "nsMemoryReporterManager.h"

namespace zen {

// Use the macro to inject all of the definitions for nsISupports.
NS_IMPL_ISUPPORTS(ZenCommonUtils, nsIZenCommonUtils)
using WindowGlobalChild = mozilla::dom::WindowGlobalChild;

namespace {
/**
 * @brief Helper function to fetch the most recent window proxy.
 * @param aWindow The window to query.
 * @returns The most recent window.
 */
static nsresult GetMostRecentWindowProxy(mozIDOMWindowProxy** aWindow) {
  nsresult rv;
  nsCOMPtr<nsIWindowMediator> med(
      do_GetService(NS_WINDOWMEDIATOR_CONTRACTID, &rv));
  if (NS_FAILED(rv)) return rv;

  if (med) return med->GetMostRecentBrowserWindow(aWindow);

  return NS_ERROR_FAILURE;
}
/**
 * @brief Helper function to query and get a reference to the window.
 * @param aWindow The window to query.
 */
static nsCOMPtr<mozIDOMWindowProxy> GetMostRecentWindow() {
  nsCOMPtr<mozIDOMWindowProxy> aWindow;
  nsresult rv = GetMostRecentWindowProxy(getter_AddRefs(aWindow));
  if (NS_FAILED(rv) || !aWindow) {
    return nullptr;
  }
  return aWindow;
}
}  // namespace

using mozilla::dom::WindowGlobalChild;

#define NS_ZEN_CAN_SHARE_FAILURE() \
  *canShare = false;               \
  return NS_OK;

NS_IMETHODIMP
ZenCommonUtils::PlayHapticFeedback() {
  // We don't have any haptic feedback on non-macOS platforms
  // so we can just return.
  if (!mozilla::StaticPrefs::zen_haptic_feedback_enabled()) {
    return NS_OK;
  }
  return PlayHapticFeedbackInternal();
}

NS_IMETHODIMP
ZenCommonUtils::ReturnToPreviousApplication() {
  ReturnToPreviousApplicationInternal();
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::IsActiveSpaceFullScreen(bool* aResult) {
  *aResult = IsActiveSpaceFullScreenInternal();
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::GetPointerPosition(int32_t* aX, int32_t* aY, bool* aResult) {
  *aX = 0;
  *aY = 0;
  *aResult = GetPointerPositionInternal(aX, aY);
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::ShouldUnloadTab(uint32_t aFlags, uint64_t aIdleMs,
                                uint64_t aThresholdMs, bool aIncludePinned,
                                bool* aResult) {
  *aResult = zen_lite_should_unload_tab(aFlags, aIdleMs, aThresholdMs,
                                        aIncludePinned);
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::GetProcessPssKb(uint64_t* aResult) {
  uint64_t pssKb = zen_lite_get_process_pss_kb();
#if defined(XP_WIN)
  if (pssKb == 0) {
    int64_t bytes = nsMemoryReporterManager::ResidentUnique();
    if (bytes > 0) {
      pssKb = static_cast<uint64_t>(bytes) / 1024;
    }
  }
#elif defined(XP_MACOSX)
  if (pssKb == 0) {
    int64_t bytes = nsMemoryReporterManager::PhysicalFootprint();
    if (bytes > 0) {
      pssKb = static_cast<uint64_t>(bytes) / 1024;
    }
  }
#endif
  *aResult = pssKb;
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::GetProcessRssKb(uint64_t* aResult) {
  uint64_t rssKb = zen_lite_get_process_rss_kb();
  if (rssKb == 0) {
    int64_t bytes = nsMemoryReporterManager::ResidentFast();
    if (bytes > 0) {
      rssKb = static_cast<uint64_t>(bytes) / 1024;
    }
  }
  *aResult = rssKb;
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::GetBrowserTreePssKb(uint64_t* aResult) {
  uint64_t pssKb = zen_lite_get_tree_pss_kb();
  if (pssKb == 0) {
    return GetProcessPssKb(aResult);
  }
  *aResult = pssKb;
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::MemoryPressureLevel(uint64_t aTotalKb, uint64_t aSoftBudgetKb,
                                    uint64_t aHardBudgetKb, uint8_t* aResult) {
  *aResult =
      zen_lite_memory_pressure_level(aTotalKb, aSoftBudgetKb, aHardBudgetKb);
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::EffectiveIdleThresholdMs(uint64_t aBaseThresholdMs,
                                         uint64_t aTotalKb,
                                         uint64_t aSoftBudgetKb,
                                         uint64_t aHardBudgetKb,
                                         uint64_t* aResult) {
  *aResult = zen_lite_effective_idle_threshold_ms(aBaseThresholdMs, aTotalKb,
                                                  aSoftBudgetKb, aHardBudgetKb);
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::ShouldUnloadForBudget(uint32_t aFlags, uint64_t aIdleMs,
                                      uint64_t aMinIdleMs,
                                      bool aIncludePinned,
                                      uint32_t aLiveEligibleCount,
                                      uint32_t aMaxLiveTabs,
                                      uint8_t aPressureLevel, bool* aResult) {
  *aResult = zen_lite_should_unload_for_budget(
      aFlags, aIdleMs, aMinIdleMs, aIncludePinned, aLiveEligibleCount,
      aMaxLiveTabs, aPressureLevel);
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::ShouldMinimizeMemory(uint32_t aDiscardedCount,
                                     uint8_t aPressureLevel,
                                     uint64_t aElapsedSinceLastMs,
                                     uint64_t aCooldownMs, bool* aResult) {
  *aResult = zen_lite_should_minimize_memory(
      aDiscardedCount, aPressureLevel, aElapsedSinceLastMs, aCooldownMs);
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::CanShare(bool* canShare) {
  auto aWindow = GetMostRecentWindow();
  if (!aWindow) {
    NS_ZEN_CAN_SHARE_FAILURE();
  }
  *canShare = IsSharingSupported();
  return NS_OK;
}

NS_IMETHODIMP
ZenCommonUtils::Share(nsIURI* url, const nsACString& title,
                      const nsACString& text, uint32_t aX, uint32_t aY,
                      uint32_t aWidth, uint32_t aHeight) {
  auto aWindow = GetMostRecentWindow();
  if (!aWindow) {
    return NS_ERROR_NOT_AVAILABLE;
  }
  if (!IsSharingSupported()) {
    return NS_OK;  // We don't want to throw an error here
  }
  return ShareInternal(aWindow, url, title, text, aX, aY, aWidth, aHeight);
}

nsresult ZenCommonUtils::ShareInternal(nsCOMPtr<mozIDOMWindowProxy>& aWindow,
                                       nsIURI* url, const nsACString& title,
                                       const nsACString& text, uint32_t aX,
                                       uint32_t aY, uint32_t aWidth,
                                       uint32_t aHeight) {
  // We shoud've had done pointer checks before, so we can assume
  // aWindow is valid.
#ifdef NS_ZEN_CAN_SHARE_NATIVE
  return ::nsZenNativeShareInternal::ShowNativeDialog(aWindow, url, title, text,
                                                      aX, aY, aWidth, aHeight);
#else
  return NS_ERROR_NOT_IMPLEMENTED;
#endif
}

auto ZenCommonUtils::IsSharingSupported() -> bool {
#if defined(XP_WIN) && !defined(__MINGW32__)
  // The first public build that supports ShareCanceled API
  return mozilla::IsWindows10BuildOrLater(18956);
#elif defined(NS_ZEN_CAN_SHARE_NATIVE)
  return NS_ZEN_CAN_SHARE_NATIVE;
#else
  return false;
#endif
}

}  // namespace zen
