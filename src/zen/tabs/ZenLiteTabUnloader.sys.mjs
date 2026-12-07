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
const MIN_COOLDOWN_SECONDS = 10;
const PRESSURE_NORMAL = 0;
const PRESSURE_SOFT = 1;
const PRESSURE_HARD = 2;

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
let hasMinimized = false;
let lastMinimizeAt = 0;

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

function isProtected(flags, includePinned) {
  if ((flags & ALWAYS_PROTECTED_MASK) !== 0) {
    return true;
  }
  return !includePinned && (flags & PINNED_MASK) !== 0;
}

function shouldUnloadTabJsFallback(flags, idleMs, thresholdMs, includePinned) {
  if (isProtected(flags, includePinned)) {
    return false;
  }
  return idleMs >= thresholdMs;
}

function memoryPressureLevel(totalKb, softBudgetKb, hardBudgetKb) {
  if (typeof Services.zen?.memoryPressureLevel === "function") {
    return Number(
      Services.zen.memoryPressureLevel(totalKb, softBudgetKb, hardBudgetKb)
    );
  }
  if (totalKb <= 0) {
    return PRESSURE_NORMAL;
  }
  if (hardBudgetKb > 0 && totalKb >= hardBudgetKb) {
    return PRESSURE_HARD;
  }
  if (softBudgetKb > 0 && totalKb >= softBudgetKb) {
    return PRESSURE_SOFT;
  }
  return PRESSURE_NORMAL;
}

function clampScaledThreshold(scaledMs, floorMs, baseMs) {
  return Math.min(baseMs, Math.max(floorMs, scaledMs));
}

function effectiveIdleThresholdMs(
  baseThresholdMs,
  totalKb,
  softBudgetKb,
  hardBudgetKb
) {
  if (typeof Services.zen?.effectiveIdleThresholdMs === "function") {
    return Number(
      Services.zen.effectiveIdleThresholdMs(
        baseThresholdMs,
        totalKb,
        softBudgetKb,
        hardBudgetKb
      )
    );
  }
  const pressure = memoryPressureLevel(totalKb, softBudgetKb, hardBudgetKb);
  if (pressure >= PRESSURE_HARD) {
    return clampScaledThreshold(
      Math.floor(baseThresholdMs / 10),
      15_000,
      baseThresholdMs
    );
  }
  if (pressure >= PRESSURE_SOFT) {
    return clampScaledThreshold(
      Math.floor(baseThresholdMs / 3),
      30_000,
      baseThresholdMs
    );
  }
  return baseThresholdMs;
}

function shouldUnloadForBudget(
  flags,
  idleMs,
  minIdleMs,
  includePinned,
  liveEligibleCount,
  maxLiveTabs,
  pressureLevel
) {
  if (typeof Services.zen?.shouldUnloadForBudget === "function") {
    return Services.zen.shouldUnloadForBudget(
      flags,
      idleMs,
      minIdleMs,
      includePinned,
      liveEligibleCount,
      maxLiveTabs,
      pressureLevel
    );
  }
  if (isProtected(flags, includePinned) || idleMs < minIdleMs) {
    return false;
  }
  return (
    (maxLiveTabs > 0 && liveEligibleCount > maxLiveTabs) ||
    pressureLevel >= PRESSURE_HARD
  );
}

function shouldMinimizeMemory(
  discardedCount,
  pressureLevel,
  elapsedSinceLastMs,
  cooldownMs
) {
  if (typeof Services.zen?.shouldMinimizeMemory === "function") {
    return Services.zen.shouldMinimizeMemory(
      discardedCount,
      pressureLevel,
      elapsedSinceLastMs,
      cooldownMs
    );
  }
  if (elapsedSinceLastMs < cooldownMs) {
    return false;
  }
  return discardedCount > 0 || pressureLevel >= PRESSURE_SOFT;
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
  return prefInt("after-seconds", 300, MIN_AFTER_SECONDS) * 1000;
}

async function getProcInfoTotalKb() {
  try {
    const info = await ChromeUtils.requestProcInfo();
    let totalBytes = info?.memory || 0;
    for (const child of info?.children ?? []) {
      totalBytes += child?.memory || 0;
    }
    return Math.floor(totalBytes / 1024);
  } catch {
    return 0;
  }
}

function readZenTreePssKb() {
  if (typeof Services.zen?.getBrowserTreePssKb === "function") {
    return Number(Services.zen.getBrowserTreePssKb()) || 0;
  }
  return 0;
}

function readSingleProcessFallbackKb() {
  const { pssKb, rssKb } = ZenLiteTabUnloader.getProcessMemoryKb();
  return pssKb || rssKb || 0;
}

function readBrowserTreeMemoryKbOrPromise() {
  const hasProcInfo =
    typeof ChromeUtils !== "undefined" &&
    typeof ChromeUtils?.requestProcInfo === "function";
  const isNonLinux = Services.appinfo?.OS && Services.appinfo.OS !== "Linux";
  if (isNonLinux && hasProcInfo) {
    return getProcInfoTotalKb().then(
      procKb => procKb || readZenTreePssKb() || readSingleProcessFallbackKb()
    );
  }
  const treeKb = readZenTreePssKb();
  if (treeKb > 0) {
    return treeKb;
  }
  if (hasProcInfo) {
    return getProcInfoTotalKb().then(
      procKb => procKb || readSingleProcessFallbackKb()
    );
  }
  return readSingleProcessFallbackKb();
}

async function getBrowserTreeMemoryKb() {
  return await readBrowserTreeMemoryKbOrPromise();
}

function triggerMemoryCompaction() {
  if (typeof Cc === "undefined" || typeof Ci === "undefined") {
    return;
  }
  try {
    Cc["@mozilla.org/memory-reporter-manager;1"]
      ?.getService?.(Ci.nsIMemoryReporterManager)
      ?.minimizeMemoryUsage?.(() => {});
  } catch {}
}

// Services.wm.getEnumerator("navigator:browser") and tab.ownerGlobal can differ
// or leave tab.ownerGlobal undefined on XUL <tab> elements in Gecko 162, so fall
// back to ownerDocument.defaultView and gBrowser comparison.
function tabBelongsToWindow(tab, win, gBrowser) {
  const owner = tab.ownerGlobal ?? tab.ownerDocument?.defaultView;
  if (!owner) {
    return false;
  }
  return owner === win || Boolean(gBrowser && owner.gBrowser === gBrowser);
}

async function sweep() {
  if (stopped) {
    return;
  }
  try {
    if (prefBool("enabled", true)) {
      const now = Date.now();
      const baseAfterMs = idleThresholdMs();
      const includePinned = prefBool("include-pinned", false);
      const maxLiveTabs = prefInt("max-live-tabs", 4, 0);
      const minIdleMs = prefInt("min-idle-seconds", 30, 0) * 1000;
      const softBudgetKb = prefInt("soft-budget-mb", 650, 0) * 1024;
      const hardBudgetKb = prefInt("hard-budget-mb", 1000, 0) * 1024;
      const memOrPromise = readBrowserTreeMemoryKbOrPromise();
      const totalKb =
        typeof memOrPromise === "number" ? memOrPromise : await memOrPromise;
      const pressureLevel = memoryPressureLevel(
        totalKb,
        softBudgetKb,
        hardBudgetKb
      );
      const effectiveAfterMs = effectiveIdleThresholdMs(
        baseAfterMs,
        totalKb,
        softBudgetKb,
        hardBudgetKb
      );

      const candidates = [];
      let liveEligible = 0;
      let order = 0;
      for (const win of Services.wm.getEnumerator("navigator:browser")) {
        const gBrowser = win.gBrowser;
        if (!gBrowser || win.closed) {
          continue;
        }
        const tabs = win.gZenWorkspaces?.allStoredTabs ?? gBrowser.tabs;
        for (const tab of tabs) {
          if (!firstSeen.has(tab)) {
            firstSeen.set(tab, now);
          }
          if (
            !tab.isConnected ||
            !tabBelongsToWindow(tab, win, gBrowser) ||
            !tab.linkedBrowser
          ) {
            continue;
          }
          const flags = computeTabFlags(tab);
          if (!isProtected(flags, includePinned)) {
            liveEligible += 1;
          }
          const seenAt = firstSeen.get(tab) ?? now;
          const lastSeenAt = Math.max(tab.lastAccessed || 0, seenAt);
          const lruAt = tab.lastAccessed || seenAt;
          candidates.push({
            win,
            gBrowser,
            tab,
            lastSeenAt,
            lruAt,
            order: order++,
          });
        }
      }

      candidates.sort((a, b) => a.lruAt - b.lruAt || a.order - b.order);

      let discardedCount = 0;
      for (const { win, gBrowser, tab, lastSeenAt } of candidates) {
        if (stopped || win.closed || !prefBool("enabled", true)) {
          break;
        }
        if (
          !tab.isConnected ||
          !tabBelongsToWindow(tab, win, gBrowser) ||
          !tab.linkedBrowser
        ) {
          continue;
        }
        const flags = computeTabFlags(tab);
        const idleMs = Math.max(0, now - lastSeenAt);
        const byAge = shouldUnloadTab(tab, now, effectiveAfterMs, includePinned);
        const byBudget =
          !byAge &&
          shouldUnloadForBudget(
            flags,
            idleMs,
            minIdleMs,
            includePinned,
            liveEligible,
            maxLiveTabs,
            pressureLevel
          );
        if (!byAge && !byBudget) {
          continue;
        }
        const browser = tab.linkedBrowser;
        const windowGlobal = browser.browsingContext?.currentWindowGlobal;
        try {
          // TabStateFlusher.flush() resolves to undefined on success and explicitly
          // false only when TabStateFlusher.resolveAll(browser, false, ...) fails.
          if ((await gBrowser.TabStateFlusher.flush(browser)) === false) {
            continue;
          }
          if (
            stopped ||
            win.closed ||
            !prefBool("enabled", true) ||
            !tab.isConnected ||
            !tabBelongsToWindow(tab, win, gBrowser) ||
            tab.linkedBrowser !== browser ||
            browser.browsingContext?.currentWindowGlobal !== windowGlobal
          ) {
            continue;
          }
          const nowAfter = Date.now();
          const currentIncludePinned = prefBool("include-pinned", false);
          const currentBaseAfterMs = idleThresholdMs();
          const currentEffectiveAfterMs = effectiveIdleThresholdMs(
            currentBaseAfterMs,
            totalKb,
            softBudgetKb,
            hardBudgetKb
          );
          const currentFlags = computeTabFlags(tab);
          const currentSeenAt = firstSeen.get(tab) ?? nowAfter;
          const currentIdleMs = Math.max(
            0,
            nowAfter - Math.max(tab.lastAccessed || 0, currentSeenAt)
          );
          const stillAge = shouldUnloadTab(
            tab,
            nowAfter,
            currentEffectiveAfterMs,
            currentIncludePinned
          );
          const stillBudget =
            !stillAge &&
            shouldUnloadForBudget(
              currentFlags,
              currentIdleMs,
              prefInt("min-idle-seconds", 30, 0) * 1000,
              currentIncludePinned,
              liveEligible,
              prefInt("max-live-tabs", 4, 0),
              pressureLevel
            );
          if (!stillAge && !stillBudget) {
            continue;
          }
          gBrowser.discardBrowser(tab);
          if (!tab.linkedPanel) {
            liveEligible = Math.max(0, liveEligible - 1);
            discardedCount += 1;
          }
        } catch (e) {
          console.error("Zen Browser Lite: could not unload tab", e);
        }
      }

      if (!stopped && prefBool("enabled", true) && prefBool("minimize-memory", true)) {
        const afterSweepNow = Date.now();
        const cooldownMs =
          prefInt("minimize-cooldown-seconds", 120, MIN_COOLDOWN_SECONDS) * 1000;
        const elapsedSinceLastMs = hasMinimized
          ? Math.max(0, afterSweepNow - lastMinimizeAt)
          : cooldownMs;
        if (
          shouldMinimizeMemory(
            discardedCount,
            pressureLevel,
            elapsedSinceLastMs,
            cooldownMs
          )
        ) {
          hasMinimized = true;
          lastMinimizeAt = afterSweepNow;
          triggerMemoryCompaction();
        }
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
    prefInt("check-seconds", 30, MIN_CHECK_SECONDS) * 1000,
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
  getBrowserTreeMemoryKb,
};
