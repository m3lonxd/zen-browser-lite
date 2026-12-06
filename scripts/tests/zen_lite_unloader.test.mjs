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

async function fixture(t, { zenService } = {}) {
  t.mock.method(Date, "now", () => now);
  let now = 1_000, callback, quit;
  const prefs = new Map([["zenlite.unloader.after-seconds", 10]]);
  const windows = [];
  const calls = [];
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
      ...(zenService ? { zen: zenService } : {}),
    },
    Cc: { "@mozilla.org/timer;1": { createInstance: () => timer } },
    Ci: { nsITimer: { TYPE_ONE_SHOT: 0 } },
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
        return browser.tab.flush ? browser.tab.flush() : true;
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
    prefs, calls, win, ZenLiteTabUnloader, TAB_FLAGS,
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
  const beforeUnload = f.add("beforeunload", { beforeUnload: true });
  const used = f.add("used", { flush: () => { used.lastAccessed = Date.now(); return true; } });
  const moved = f.add("moved", { flush: () => { moved.ownerGlobal = {}; return true; } });
  const navigated = f.add("navigated", { flush: () => {
    navigated.linkedBrowser.browsingContext.currentWindowGlobal = {};
    return true;
  } });
  await f.tick();
  await f.tick(10_000);
  assert.deepEqual(f.calls, ["flush:failed", "flush:beforeunload", "discard:beforeunload", "flush:used", "flush:moved", "flush:navigated"]);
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
