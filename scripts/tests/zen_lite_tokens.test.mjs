// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

import assert from "node:assert/strict";
import { copyFileSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import test from "node:test";

const tokens = new URL("../../src/zen/tokens/tokens.mjs", import.meta.url);
const wrapper = new URL("../../rust/tokens-rs/index.cjs", import.meta.url);
const tokensStudio = new URL("../tokens_studio.mjs", import.meta.url);
const scriptsWrapper = new URL("../../rust/scripts-rs/index.cjs", import.meta.url);

test("relocatable token bridge falls back without a binary and passes the caller's directory to both wires", async t => {
  const root = realpathSync(mkdtempSync(join(tmpdir(), "zen-lite-tokens-")));
  const cwd = process.cwd();
  const oldMode = process.env.RUST_ANYTHING_MODE;
  const oldUnit = process.env.RUST_ANYTHING_UNIT_TOKENS;
  const require = createRequire(import.meta.url);
  const loadNative = require.extensions[".node"];
  t.after(() => {
    require.extensions[".node"] = loadNative;
    process.chdir(cwd);
    delete process.env.RUST_ANYTHING_MODE;
    delete process.env.RUST_ANYTHING_UNIT_TOKENS;
    if (oldMode !== undefined) process.env.RUST_ANYTHING_MODE = oldMode;
    if (oldUnit !== undefined) process.env.RUST_ANYTHING_UNIT_TOKENS = oldUnit;
    rmSync(root, { recursive: true });
  });
  const addonDir = join(root, "checkout with spaces", "rust", "tokens-rs");
  const tokensDir = join(root, "checkout with spaces", "engine", "zen", "tokens");
  const otherCwd = join(root, "unrelated");
  const decoyDir = join(otherCwd, "src", "zen", "tokens");
  for (const dir of [addonDir, tokensDir, decoyDir]) mkdirSync(dir, { recursive: true });
  copyFileSync(wrapper, join(addonDir, "index.cjs"));
  copyFileSync(tokens, join(tokensDir, "tokens.mjs"));
  writeFileSync(join(tokensDir, "probe.tokens.json"), '{"space":{"--probe":{"value":"1px"}}}');
  writeFileSync(join(decoyDir, "decoy.tokens.json"), '{"space":{"--decoy":{"value":"2px"}}}');
  process.chdir(otherCwd);
  delete process.env.RUST_ANYTHING_MODE;
  delete process.env.RUST_ANYTHING_UNIT_TOKENS;
  const source = pathToFileURL(join(tokensDir, "tokens.mjs")).href;
  const { mergeZenTokens } = await import(`${source}?without-addon`);
  assert.deepEqual(mergeZenTokens({ space: [] }), {
    space: [{ name: "--probe", value: "1px" }],
  });
  process.env.RUST_ANYTHING_MODE = "new";
  await assert.rejects(import(`${source}?required-addon`), { code: "MODULE_NOT_FOUND" });

  // A JS stand-in for the N-API boundary, not a native/Rust parity test.
  const addon = join(addonDir, "tokens_rs.node");
  writeFileSync(addon, "");
  const calls = [];
  let result;
  require.extensions[".node"] = (module, path) => {
    assert.equal(path, addon);
    module.exports = {
      rustAnythingWireInit(_input, output, length) { result = output; length[1] = 1; },
      mergeZenTokensWire(dir) { calls.push(["wire", dir]); result[0] = 3; return 1; },
      mergeZenTokens(json, dir) { calls.push(["json", dir, JSON.parse(json)]); return "false"; },
    };
  };
  const native = await import(`${source}?with-addon`);
  assert.equal(native.mergeZenTokens({ space: [] }), true);
  assert.equal(native.mergeZenTokens(new Set([1])), false);
  assert.deepEqual(calls, [["wire", tokensDir], ["json", tokensDir, { $set: [1] }]]);
  process.env.RUST_ANYTHING_MODE = "old";
  const old = await import(`${source}?forced-js`);
  assert.deepEqual(old.mergeZenTokens({ space: [] }), mergeZenTokens({ space: [] }));
});

test("scripts-rs bridge falls back cleanly without .node and matches RUST_ANYTHING_MODE=old", async t => {
  const root = realpathSync(mkdtempSync(join(tmpdir(), "zen-lite-scripts-")));
  const oldMode = process.env.RUST_ANYTHING_MODE;
  const oldUnit = process.env.RUST_ANYTHING_UNIT_SCRIPTS;
  t.after(() => {
    delete process.env.RUST_ANYTHING_MODE;
    delete process.env.RUST_ANYTHING_UNIT_SCRIPTS;
    if (oldMode !== undefined) process.env.RUST_ANYTHING_MODE = oldMode;
    if (oldUnit !== undefined) process.env.RUST_ANYTHING_UNIT_SCRIPTS = oldUnit;
    rmSync(root, { recursive: true });
  });

  const scriptsDir = join(root, "scripts");
  const tokensDir = join(root, "src", "zen", "tokens");
  const addonDir = join(root, "rust", "scripts-rs");
  for (const dir of [scriptsDir, tokensDir, addonDir]) mkdirSync(dir, { recursive: true });
  copyFileSync(tokensStudio, join(scriptsDir, "tokens_studio.mjs"));
  copyFileSync(tokens, join(tokensDir, "tokens.mjs"));
  copyFileSync(scriptsWrapper, join(addonDir, "index.cjs"));
  writeFileSync(join(tokensDir, "base.tokens.json"), '{"space":{"--zen-gap":{"value":"8px"}}}');

  delete process.env.RUST_ANYTHING_MODE;
  delete process.env.RUST_ANYTHING_UNIT_SCRIPTS;
  const isoUrl = pathToFileURL(join(scriptsDir, "tokens_studio.mjs")).href;

  const fallback = await import(`${isoUrl}?without-addon`);
  assert.equal(fallback.preferFirefoxColor("#ffffff80"), "var(--color-white-alpha-50)");
  assert.equal(fallback.preferFirefoxColor("white"), "white");
  const sample = { space: { "--zen-gap": { value: "8px" } } };
  assert.equal(
    fallback.formatTokensFile(sample),
    '{\n  "space": {\n    "--zen-gap": { "value": "8px" }\n  }\n}\n'
  );
  assert.ok(fallback.buildStudioFile().includes('"zen-gap"'));

  process.env.RUST_ANYTHING_MODE = "new";
  await assert.rejects(import(`${isoUrl}?required-addon`), { code: "MODULE_NOT_FOUND" });

  process.env.RUST_ANYTHING_MODE = "old";
  const jsOnly = await import(`${tokensStudio.href}?forced-old`);
  delete process.env.RUST_ANYTHING_MODE;
  const current = await import(`${tokensStudio.href}?default-or-rust`);

  for (const input of ["#ffffff80", "rgba(0%, 0%, 0%, 10%)", "white", "not-a-color"]) {
    assert.equal(current.preferFirefoxColor(input), jsOnly.preferFirefoxColor(input));
  }
  assert.equal(current.formatTokensFile(sample), jsOnly.formatTokensFile(sample));
  assert.equal(current.buildStudioFile(), jsOnly.buildStudioFile());
});
