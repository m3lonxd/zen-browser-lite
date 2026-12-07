// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

test("low-memory prefs include cross-platform Windows, macOS and Linux guards", () => {
  const yaml = fs.readFileSync(
    path.join(ROOT, "prefs/zen/zen-lite-memory.yaml"),
    "utf8"
  );
  for (const needle of [
    "dom.ipc.processPrelaunch.enabled",
    "dom.ipc.processCount.webIsolated",
    "zenlite.unloader.enabled",
    "browser.tabs.unloadOnLowMemory",
    "browser.low_commit_space_threshold_mb",
    "defined(XP_WIN) || defined(XP_LINUX)",
    "browser.low_commit_space_threshold_percent",
    "defined(XP_LINUX)",
  ]) {
    assert.ok(yaml.includes(needle), `Missing ${needle} in zen-lite-memory.yaml`);
  }
});

test("Windows, macOS and Linux launchers isolate remoting identity and profile", () => {
  const launchers = [
    "scripts/launchers/zen-lite.ps1",
    "scripts/launchers/install-windows.ps1",
    "scripts/launchers/install-macos.sh",
    "scripts/launchers/install-linux.sh",
  ];
  for (const rel of launchers) {
    const abs = path.join(ROOT, rel);
    assert.ok(fs.existsSync(abs), `Missing launcher ${rel}`);
    const body = fs.readFileSync(abs, "utf8");
    assert.ok(
      body.includes("MOZ_APP_REMOTINGNAME"),
      `${rel} must isolate MOZ_APP_REMOTINGNAME`
    );
    assert.ok(
      body.toLowerCase().includes("profile"),
      `${rel} must isolate profile directory`
    );
    if (rel.endsWith(".sh")) {
      execFileSync("bash", ["-n", abs], { stdio: "pipe" });
    }
  }
});

test("GitHub Actions release, CI & watcher workflows use free runners and self-hosted updater", () => {
  const ci = fs.readFileSync(
    path.join(ROOT, ".github/workflows/zen-lite-ci.yml"),
    "utf8"
  );
  const rel = fs.readFileSync(
    path.join(ROOT, ".github/workflows/zen-lite-release.yml"),
    "utf8"
  );
  const watch = fs.readFileSync(
    path.join(ROOT, ".github/workflows/zen-lite-upstream-watch.yml"),
    "utf8"
  );
  for (const content of [ci, rel, watch]) {
    assert.ok(
      !content.toLowerCase().includes("blacksmith"),
      "Workflows must use free standard GitHub runners, not blacksmith"
    );
    assert.ok(
      !content.includes("DEPLOY_KEY"),
      "Workflows must not depend on private DEPLOY_KEY secret"
    );
  }
  assert.ok(ci.includes("x86_64-pc-windows-msvc"));
  assert.ok(ci.includes("aarch64-apple-darwin"));
  assert.ok(rel.includes("zen-lite-win-") && rel.includes("installer.exe"));
  assert.ok(rel.includes("zen-lite-macos-") && rel.includes(".dmg"));
  assert.ok(rel.includes("zen-lite-linux-"));
  assert.ok(rel.includes("zen_lite_mar_release.py"));
  assert.ok(rel.includes("zen-updates.nexguard.duckdns.org"));
  assert.ok(watch.includes("zen-browser/desktop"));
  assert.ok(watch.includes("zen-updates.nexguard.duckdns.org"));
});

test("surfer.json and public_key.der bind updates to Zen Browser Lite self-hosted server", () => {
  const surfer = JSON.parse(
    fs.readFileSync(path.join(ROOT, "surfer.json"), "utf8")
  );
  assert.equal(surfer.updateHostname, "zen-updates.nexguard.duckdns.org");
  assert.equal(surfer.brands.release.release.github.repo, "m3lonxd/zen-browser-lite");
  assert.equal(surfer.brands.twilight.release.github.repo, "m3lonxd/zen-browser-lite");

  const derBytes = fs.readFileSync(path.join(ROOT, "build/signing/public_key.der"));
  const sha256 = crypto.createHash("sha256").update(derBytes).digest("hex");
  assert.equal(
    sha256,
    "460adb305b0f1297782ec54023b1712ef0560b7a13207ea145db9c95fca03852"
  );
  assert.notEqual(
    sha256,
    "036b2d0fb6d081023463ff4b26bbb48a8ec330414ab1eb36999d953d8523aa8b"
  );
});

test("all platform mozconfigs are present and not ignored by git", () => {
  for (const osName of ["common", "linux", "windows", "macos"]) {
    const relPath = `configs/${osName}/mozconfig`;
    assert.ok(fs.existsSync(path.join(ROOT, relPath)), `Missing ${relPath}`);
    const out = execFileSync("git", ["status", "--porcelain", "--", relPath], {
      cwd: ROOT,
      encoding: "utf8",
    });
    assert.ok(!out.startsWith("!!"), `${relPath} must not be gitignored`);
  }
});
