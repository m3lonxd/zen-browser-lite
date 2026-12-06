// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

/**
 * Timed background tab unloader for Zen Browser Lite.
 *
 * Unloads tabs unused for `zenlite.unloader.after-seconds` while protecting
 * visible, media-playing, busy, Glance, empty, and (unless opted in) pinned or
 * essential tabs. Flushes session state before a non-forced `discardBrowser`.
 * This cannot save fields that SessionStore does not capture.
 */

const PREFIX = "zenlite.unloader.";
const MIN_CHECK_SECONDS = 5;
const MIN_AFTER_SECONDS = 10;

function prefInt(name, fallback, min) {
  let value;
  try {
    value = Services.prefs.getIntPref(PREFIX + name, fallback);
  } catch {
    value = fallback;
  }
  return Math.max(min, value);
}

function prefBool(name, fallback) {
  try {
    return Services.prefs.getBoolPref(PREFIX + name, fallback);
  } catch {
    return fallback;
  }
}

const firstSeen = new WeakMap();
let initialized = false;
let stopped = false;
let timer = null;

function isProtected(tab, includePinned) {
  const browser = tab.linkedBrowser;
  return (
    !tab.linkedPanel ||
    tab.selected ||
    tab.closing ||
    tab.undiscardable ||
    tab.hasAttribute("zen-glance-tab") ||
    tab.hasAttribute("zen-empty-tab") ||
    tab.hasAttribute("busy") ||
    tab.hasAttribute("soundplaying") ||
    tab.hasAttribute("sharing") ||
    tab.hasAttribute("pictureinpicture") ||
    (!includePinned && (tab.pinned || tab.hasAttribute("zen-essential"))) ||
    !browser ||
    browser.zenModeActive ||
    browser.docShellIsActive
  );
}

function hasBeenIdle(tab, now, afterMs) {
  return now - Math.max(tab.lastAccessed || 0, firstSeen.get(tab)) >= afterMs;
}

function idleThresholdMs() {
  return prefInt("after-seconds", 600, MIN_AFTER_SECONDS) * 1000;
}

async function sweepWindow(win, now, afterMs, includePinned) {
  const gBrowser = win.gBrowser;
  if (!gBrowser || win.closed) {
    return;
  }
  const tabs = win.gZenWorkspaces?.allStoredTabs ?? gBrowser.tabs;
  for (const tab of tabs) {
    if (stopped || win.closed || !prefBool("enabled", true)) {
      return;
    }
    if (!firstSeen.has(tab)) {
      firstSeen.set(tab, now);
    }
    if (
      !tab.isConnected ||
      tab.ownerGlobal !== win ||
      isProtected(tab, includePinned) ||
      !hasBeenIdle(tab, now, afterMs)
    ) {
      continue;
    }
    const browser = tab.linkedBrowser;
    const windowGlobal = browser.browsingContext?.currentWindowGlobal;
    try {
      if (!(await gBrowser.TabStateFlusher.flush(browser))) {
        continue;
      }
      // A flush yields to the UI: do not discard a tab that moved, navigated,
      // was used or gained a protection while awaiting session state.
      if (
        stopped ||
        win.closed ||
        !prefBool("enabled", true) ||
        !tab.isConnected ||
        tab.ownerGlobal !== win ||
        tab.linkedBrowser !== browser ||
        browser.browsingContext?.currentWindowGlobal !== windowGlobal ||
        isProtected(tab, prefBool("include-pinned", false)) ||
        !hasBeenIdle(tab, Date.now(), idleThresholdMs())
      ) {
        continue;
      }
      gBrowser.discardBrowser(tab);
    } catch (e) {
      console.error("Zen Browser Lite: could not unload tab", e);
    }
  }
}

async function sweep() {
  if (stopped) {
    return;
  }
  try {
    if (prefBool("enabled", true)) {
      const now = Date.now();
      const afterMs = idleThresholdMs();
      const includePinned = prefBool("include-pinned", false);
      for (const win of Services.wm.getEnumerator("navigator:browser")) {
        await sweepWindow(win, now, afterMs, includePinned);
      }
    }
  } catch (e) {
    console.error("Zen Browser Lite: unloader sweep failed", e);
  }
  schedule();
}

function schedule() {
  if (stopped) {
    return;
  }
  timer ??= Cc["@mozilla.org/timer;1"].createInstance(Ci.nsITimer);
  timer.initWithCallback(
    sweep,
    prefInt("check-seconds", 60, MIN_CHECK_SECONDS) * 1000,
    Ci.nsITimer.TYPE_ONE_SHOT
  );
}

export const ZenLiteTabUnloader = {
  init() {
    if (initialized || stopped) {
      return;
    }
    initialized = true;
    Services.obs.addObserver(function onQuit() {
      stopped = true;
      timer?.cancel();
      try {
        Services.obs.removeObserver(onQuit, "quit-application-granted");
      } catch {}
    }, "quit-application-granted");
    schedule();
  },
};
