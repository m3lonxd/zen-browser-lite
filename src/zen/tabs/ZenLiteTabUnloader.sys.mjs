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

export const TAB_FLAGS = {
  UNLOADED: 1 << 0,
  SELECTED: 1 << 1,
  CLOSING: 1 << 2,
  GLANCE: 1 << 3,
  EMPTY: 1 << 4,
  BUSY: 1 << 5,
  SOUND_PLAYING: 1 << 6,
  SHARING: 1 << 7,
  PIP: 1 << 8,
  PINNED: 1 << 9,
  ESSENTIAL: 1 << 10,
  ACTIVE_DOCSHELL: 1 << 11,
  UNDISCARDABLE: 1 << 12,
  ZEN_MODE_ACTIVE: 1 << 13,
};

const ALWAYS_PROTECTED_MASK =
  TAB_FLAGS.UNLOADED |
  TAB_FLAGS.SELECTED |
  TAB_FLAGS.CLOSING |
  TAB_FLAGS.GLANCE |
  TAB_FLAGS.EMPTY |
  TAB_FLAGS.BUSY |
  TAB_FLAGS.SOUND_PLAYING |
  TAB_FLAGS.SHARING |
  TAB_FLAGS.PIP |
  TAB_FLAGS.ACTIVE_DOCSHELL |
  TAB_FLAGS.UNDISCARDABLE |
  TAB_FLAGS.ZEN_MODE_ACTIVE;

const PINNED_MASK = TAB_FLAGS.PINNED | TAB_FLAGS.ESSENTIAL;

export function computeTabFlags(tab) {
  const browser = tab.linkedBrowser;
  let flags = 0;
  if (!tab.linkedPanel) flags |= TAB_FLAGS.UNLOADED;
  if (tab.selected) flags |= TAB_FLAGS.SELECTED;
  if (tab.closing) flags |= TAB_FLAGS.CLOSING;
  if (tab.hasAttribute("zen-glance-tab")) flags |= TAB_FLAGS.GLANCE;
  if (tab.hasAttribute("zen-empty-tab")) flags |= TAB_FLAGS.EMPTY;
  if (tab.hasAttribute("busy")) flags |= TAB_FLAGS.BUSY;
  if (tab.hasAttribute("soundplaying")) flags |= TAB_FLAGS.SOUND_PLAYING;
  if (tab.hasAttribute("sharing")) flags |= TAB_FLAGS.SHARING;
  if (tab.hasAttribute("pictureinpicture")) flags |= TAB_FLAGS.PIP;
  if (tab.pinned) flags |= TAB_FLAGS.PINNED;
  if (tab.hasAttribute("zen-essential")) flags |= TAB_FLAGS.ESSENTIAL;
  if (browser?.docShellIsActive) flags |= TAB_FLAGS.ACTIVE_DOCSHELL;
  if (tab.undiscardable) flags |= TAB_FLAGS.UNDISCARDABLE;
  if (browser?.zenModeActive) flags |= TAB_FLAGS.ZEN_MODE_ACTIVE;
  return flags;
}

function shouldUnloadTabJsFallback(flags, idleMs, thresholdMs, includePinned) {
  if ((flags & ALWAYS_PROTECTED_MASK) !== 0) {
    return false;
  }
  if (!includePinned && (flags & PINNED_MASK) !== 0) {
    return false;
  }
  return idleMs >= thresholdMs;
}

export function shouldUnloadTab(tab, now, afterMs, includePinned) {
  const browser = tab.linkedBrowser;
  if (!browser) {
    return false;
  }
  const flags = computeTabFlags(tab);
  const seenAt = firstSeen.get(tab) ?? now;
  const idleMs = Math.max(0, now - Math.max(tab.lastAccessed || 0, seenAt));
  if (typeof Services.zen?.shouldUnloadTab === "function") {
    return Services.zen.shouldUnloadTab(flags, idleMs, afterMs, includePinned);
  }
  return shouldUnloadTabJsFallback(flags, idleMs, afterMs, includePinned);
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
      !shouldUnloadTab(tab, now, afterMs, includePinned)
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
        !shouldUnloadTab(
          tab,
          Date.now(),
          idleThresholdMs(),
          prefBool("include-pinned", false)
        )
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
  getProcessMemoryKb() {
    if (
      typeof Services.zen?.getProcessPssKb === "function" &&
      typeof Services.zen?.getProcessRssKb === "function"
    ) {
      return {
        pssKb: Number(Services.zen.getProcessPssKb()),
        rssKb: Number(Services.zen.getProcessRssKb()),
      };
    }
    return { pssKb: 0, rssKb: 0 };
  },
};
