// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";

const source = new URL("../../src/zen/tabs/ZenLiteTabUnloader.sys.mjs", import.meta.url);
const rustTabUnloaderPath = fileURLToPath(
  new URL("../../src/zen/rust/zen_lite_core/src/tab_unloader.rs", import.meta.url)
);
let serial = 0;

async function fixture(t, { zenService, procInfo, os } = {}) {
  t.mock.method(Date, "now", () => now);
  let now = 1_000, callback, quit;
  const prefs = new Map([["zenlite.unloader.after-seconds", 10]]);
  const windows = [];
  const calls = [];
  const minimizeCalls = [];
  const timer = {
    initWithCallback(fn) { callback = fn; },
    cancel() { callback = null; },
  };
  const globals = {
    Services: {
      prefs: {
        getIntPref: (name, def) => prefs.get(name) ?? def,
        getBoolPref: (name, def) => prefs.get(name) ?? def,
      },
      wm: { getEnumerator: () => windows },
      obs: { addObserver(fn) { quit = fn; }, removeObserver() {} },
      ...(os ? { appinfo: { OS: os } } : {}),
      ...(zenService ? { zen: zenService } : {}),
    },
    ...(procInfo ? { ChromeUtils: { requestProcInfo: procInfo } } : {}),
    Cc: {
      "@mozilla.org/timer;1": { createInstance: () => timer },
      "@mozilla.org/memory-reporter-manager;1": {
        getService: () => ({
          minimizeMemoryUsage(cb) {
            minimizeCalls.push(now);
            cb?.();
          },
        }),
      },
    },
    Ci: { nsITimer: { TYPE_ONE_SHOT: 0 }, nsIMemoryReporterManager: {} },
  };
  Object.assign(globalThis, globals);
  t.after(() => Object.keys(globals).forEach(key => delete globalThis[key]));
  const win = { gZenWorkspaces: { allStoredTabs: [] } };
  windows.push(win);
  win.gBrowser = {
    tabs: [],
    TabStateFlusher: {
      async flush(browser) {
        calls.push(`flush:${browser.tab.name}`);
        return browser.tab.flush ? browser.tab.flush() : undefined;
      },
    },
    discardBrowser(tab, options) {
      assert.notEqual(options?.forceDiscard, true);
      calls.push(`discard:${tab.name}`);
      if (!tab.beforeUnload) {
        tab.linkedPanel = "";
      }
    },
  };
  const { ZenLiteTabUnloader, TAB_FLAGS } = await import(`${source.href}?fixture=${++serial}`);
  ZenLiteTabUnloader.init();
  return {
    prefs, calls, minimizeCalls, win, ZenLiteTabUnloader, TAB_FLAGS,
    add(name, props = {}, attrs = []) {
      const tab = {
        name, linkedPanel: "panel", isConnected: true, ownerGlobal: win,
        hasAttribute: attr => attrs.includes(attr), ...props,
      };
      tab.linkedBrowser = {
        tab, browsingContext: { currentWindowGlobal: {} }, ...props.linkedBrowser,
      };
      win.gZenWorkspaces.allStoredTabs.push(tab);
      return tab;
    },
    tick(ms = 0) {
      now += ms;
      const fn = callback;
      callback = null;
      return fn();
    },
    hasTimer: () => !!callback,
    quit: () => quit(),
  };
}

test("uses Zen's workspace list and protections; honors idle and pinned opt-in", async t => {
  const f = await fixture(t);
  const background = f.add("other-workspace");
  for (const attr of ["zen-glance-tab", "zen-empty-tab", "busy", "soundplaying", "sharing", "pictureinpicture", "zen-essential"]) {
    f.add(attr, {}, [attr]);
  }
  for (const prop of ["selected", "closing", "undiscardable", "pinned"]) {
    f.add(prop, { [prop]: true });
  }
  f.add("pending", { linkedPanel: "" });
  f.add("active", { linkedBrowser: { docShellIsActive: true } });
  f.add("zen-active", { linkedBrowser: { zenModeActive: true } });
  await f.tick();
  await f.tick(9_999);
  assert.deepEqual(f.calls, []);
  await f.tick(1);
  assert.deepEqual(f.calls, ["flush:other-workspace", "discard:other-workspace"]);
  assert.equal(background.linkedPanel, "");
  f.prefs.set("zenlite.unloader.include-pinned", true);
  await f.tick();
  assert.deepEqual(f.calls.slice(2), ["flush:zen-essential", "discard:zen-essential", "flush:pinned", "discard:pinned"]);
});

test("does not force discard, skips failed flushes and rechecks races", async t => {
  const f = await fixture(t);
  f.add("failed", { flush: () => false });
  const voidFlush = f.add("void-flush", { flush: () => undefined });
  const beforeUnload = f.add("beforeunload", { beforeUnload: true });
  const used = f.add("used", { flush: () => { used.lastAccessed = Date.now(); return undefined; } });
  const moved = f.add("moved", { flush: () => { moved.ownerGlobal = {}; return undefined; } });
  const navigated = f.add("navigated", { flush: () => {
    navigated.linkedBrowser.browsingContext.currentWindowGlobal = {};
    return undefined;
  } });
  await f.tick();
  await f.tick(10_000);
  assert.deepEqual(f.calls, ["flush:failed", "flush:void-flush", "discard:void-flush", "flush:beforeunload", "discard:beforeunload", "flush:used", "flush:moved", "flush:navigated"]);
  assert.equal(voidFlush.linkedPanel, "");
  assert.equal(beforeUnload.linkedPanel, "panel");
});

test("a pending flush cannot overlap another sweep or discard during shutdown", async t => {
  const f = await fixture(t);
  let resolve;
  f.add("pending-flush", { flush: () => new Promise(done => { resolve = done; }) });
  await f.tick();
  const sweeping = f.tick(10_000);
  assert.equal(f.hasTimer(), false);
  f.quit();
  resolve(true);
  await sweeping;
  assert.equal(f.hasTimer(), false);
  assert.deepEqual(f.calls, ["flush:pending-flush"]);
});

test("delegates unload decisions and process memory metrics to Services.zen when present", async t => {
  const zenCalls = [];
  const f = await fixture(t, {
    zenService: {
      shouldUnloadTab(flags, idleMs, thresholdMs, includePinned) {
        zenCalls.push({ flags, idleMs, thresholdMs, includePinned });
        return flags === 0 && idleMs >= thresholdMs;
      },
      getProcessPssKb: () => 42_500,
      getProcessRssKb: () => 98_200,
    },
  });
  f.add("idle-candidate");
  f.add("pinned-candidate", { pinned: true });
  await f.tick();
  await f.tick(10_000);
  assert.ok(zenCalls.length >= 2);
  assert.deepEqual(zenCalls[0], {
    flags: 0,
    idleMs: 0,
    thresholdMs: 10_000,
    includePinned: false,
  });
  assert.deepEqual(zenCalls[1], {
    flags: f.TAB_FLAGS.PINNED,
    idleMs: 0,
    thresholdMs: 10_000,
    includePinned: false,
  });
  assert.ok(
    zenCalls.some(
      call => call.flags === 0 && call.idleMs === 10_000 && call.thresholdMs === 10_000 && call.includePinned === false
    )
  );
  assert.deepEqual(f.calls, ["flush:idle-candidate", "discard:idle-candidate"]);
  assert.deepEqual(f.ZenLiteTabUnloader.getProcessMemoryKb(), {
    pssKb: 42_500,
    rssKb: 98_200,
  });
});

test("TAB_FLAGS bit positions match tab_unloader.rs FLAG_* constants", async t => {
  const f = await fixture(t);
  const rustSrc = fs.readFileSync(rustTabUnloaderPath, "utf8");
  const rustFlags = {};
  for (const match of rustSrc.matchAll(/pub const FLAG_([A-Z0-9_]+): u32 = 1 << (\d+);/g)) {
    rustFlags[match[1]] = 1 << Number(match[2]);
  }
  assert.deepEqual(f.TAB_FLAGS, rustFlags);
  assert.equal(Object.keys(f.TAB_FLAGS).length, 14);
});

test("evicts oldest idle tabs first when exceeding max-live-tabs once past min-idle-seconds", async t => {
  const f = await fixture(t);
  f.prefs.set("zenlite.unloader.after-seconds", 600);
  f.prefs.set("zenlite.unloader.max-live-tabs", 2);
  f.prefs.set("zenlite.unloader.min-idle-seconds", 30);

  const tabNew = f.add("new", { lastAccessed: 950 });
  const tabOldest = f.add("oldest", { lastAccessed: 200 });
  const tabMid = f.add("mid", { lastAccessed: 500 });
  const tabSecond = f.add("second", { lastAccessed: 700 });

  await f.tick();
  assert.deepEqual(f.calls, []);
  await f.tick(30_000);
  assert.deepEqual(f.calls, [
    "flush:oldest",
    "discard:oldest",
    "flush:mid",
    "discard:mid",
  ]);
  assert.equal(tabOldest.linkedPanel, "");
  assert.equal(tabMid.linkedPanel, "");
  assert.equal(tabSecond.linkedPanel, "panel");
  assert.equal(tabNew.linkedPanel, "panel");
});

test("memory budget pressure shortens idle threshold and ChromeUtils fallback works on non-Linux", async t => {
  let procBytes = 700 * 1024 * 1024;
  const f = await fixture(t, {
    os: "WINNT",
    procInfo: async () => ({
      memory: 200 * 1024 * 1024,
      children: [{ memory: procBytes - 200 * 1024 * 1024 }],
    }),
  });
  f.prefs.set("zenlite.unloader.after-seconds", 300);
  f.prefs.set("zenlite.unloader.soft-budget-mb", 650);
  f.prefs.set("zenlite.unloader.hard-budget-mb", 1000);
  f.prefs.set("zenlite.unloader.max-live-tabs", 0);
  f.prefs.set("zenlite.unloader.min-idle-seconds", 30);

  assert.equal(await f.ZenLiteTabUnloader.getBrowserTreeMemoryKb(), 700 * 1024);

  const softTab = f.add("soft-tab");
  await f.tick();
  // Under soft pressure (>= 650 MB), 300s shrinks to 100s.
  await f.tick(99_999);
  assert.deepEqual(f.calls, []);
  await f.tick(1);
  assert.deepEqual(f.calls, ["flush:soft-tab", "discard:soft-tab"]);
  assert.equal(softTab.linkedPanel, "");

  // Under hard pressure (>= 1000 MB), eligible tab past min-idle-seconds is evicted immediately.
  procBytes = 1050 * 1024 * 1024;
  const hardTab = f.add("hard-tab");
  await f.tick(1_000);
  assert.equal(hardTab.linkedPanel, "panel");
  await f.tick(29_999);
  assert.equal(hardTab.linkedPanel, "panel");
  await f.tick(1);
  assert.deepEqual(f.calls.slice(2), ["flush:hard-tab", "discard:hard-tab"]);
  assert.equal(hardTab.linkedPanel, "");
});

test("minimizeMemoryUsage triggers after discard/pressure and honors cooldown", async t => {
  let treeKb = 200 * 1024;
  const f = await fixture(t, {
    zenService: {
      shouldUnloadTab: (flags, idleMs, thresholdMs) =>
        flags === 0 && idleMs >= thresholdMs,
      getBrowserTreePssKb: () => treeKb,
    },
  });
  f.prefs.set("zenlite.unloader.minimize-cooldown-seconds", 120);
  f.prefs.set("zenlite.unloader.max-live-tabs", 0);

  f.add("tab-a");
  await f.tick();
  assert.equal(f.minimizeCalls.length, 0);

  // First discard triggers compaction immediately.
  await f.tick(10_000);
  assert.equal(f.minimizeCalls.length, 1);

  // Within 120s cooldown, even soft pressure does not compact again.
  treeKb = 700 * 1024;
  await f.tick(60_000);
  assert.equal(f.minimizeCalls.length, 1);

  // Once cooldown expires, soft pressure compacts again.
  await f.tick(60_000);
  assert.equal(f.minimizeCalls.length, 2);
});

test("delegates tree memory and budget policy methods to Services.zen when provided", async t => {
  const seen = [];
  const f = await fixture(t, {
    zenService: {
      getBrowserTreePssKb: () => 800 * 1024,
      memoryPressureLevel: (totalKb, softKb, hardKb) => {
        seen.push(["pressure", totalKb, softKb, hardKb]);
        return 1;
      },
      effectiveIdleThresholdMs: (baseMs, totalKb, softKb, hardKb) => {
        seen.push(["threshold", baseMs, totalKb, softKb, hardKb]);
        return 100_000;
      },
      shouldUnloadTab: (flags, idleMs, thresholdMs, includePinned) => {
        seen.push(["unload", flags, idleMs, thresholdMs, includePinned]);
        return false;
      },
      shouldUnloadForBudget: (...args) => {
        seen.push(["budget", ...args]);
        return true;
      },
      shouldMinimizeMemory: (...args) => {
        seen.push(["minimize", ...args]);
        return true;
      },
    },
  });
  f.add("delegated-tab");
  await f.tick();
  assert.ok(seen.some(e => e[0] === "pressure" && e[1] === 800 * 1024));
  assert.ok(seen.some(e => e[0] === "threshold" && e[1] === 10_000));
  assert.ok(seen.some(e => e[0] === "budget"));
  assert.ok(seen.some(e => e[0] === "minimize"));
  assert.deepEqual(f.calls, ["flush:delegated-tab", "discard:delegated-tab"]);
  assert.equal(f.minimizeCalls.length, 1);
});

test("matches window via gBrowser when tab.ownerGlobal is a distinct wrapper and aborts if moved", async t => {
  const f = await fixture(t);
  const wrapperWin = { gBrowser: f.win.gBrowser };
  const idle = f.add("wrapped-owner", { ownerGlobal: wrapperWin });
  const movedWrapper = f.add("moved-wrapper", {
    ownerGlobal: wrapperWin,
    flush: () => {
      movedWrapper.ownerGlobal = { gBrowser: {} };
      return undefined;
    },
  });
  await f.tick();
  await f.tick(10_000);
  assert.deepEqual(f.calls, [
    "flush:wrapped-owner",
    "discard:wrapped-owner",
    "flush:moved-wrapper",
  ]);
  assert.equal(idle.linkedPanel, "");
  assert.equal(movedWrapper.linkedPanel, "panel");
});

test("falls back to tab.ownerDocument.defaultView when tab.ownerGlobal is undefined (Gecko 162) and aborts if moved", async t => {
  const f = await fixture(t);
  const idle = f.add("default-view-tab", {
    ownerGlobal: undefined,
    ownerDocument: { defaultView: f.win },
  });
  const movedDoc = f.add("moved-doc-tab", {
    ownerGlobal: undefined,
    ownerDocument: { defaultView: f.win },
    flush: () => {
      movedDoc.ownerDocument = { defaultView: {} };
      return undefined;
    },
  });
  await f.tick();
  await f.tick(10_000);
  assert.deepEqual(f.calls, [
    "flush:default-view-tab",
    "discard:default-view-tab",
    "flush:moved-doc-tab",
  ]);
  assert.equal(idle.linkedPanel, "");
  assert.equal(movedDoc.linkedPanel, "panel");
});
