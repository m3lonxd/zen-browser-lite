// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

(() => {
  const RELEASE_BASE =
    "https://github.com/m3lonxd/zen-browser-lite/releases/latest/download";
  const LATEST_RELEASE_URL =
    "https://github.com/m3lonxd/zen-browser-lite/releases/latest";
  const LATEST_API_URL =
    "https://api.github.com/repos/m3lonxd/zen-browser-lite/releases/latest";
  const ASSETS = {
    winExe: {
      label: "Windows Kurulum (.exe) İndir",
      fileName: "zen-lite-win-x86_64-installer.exe",
      url: `${RELEASE_BASE}/zen-lite-win-x86_64-installer.exe`,
      osKey: "windows",
    },
    macArm: {
      label: "macOS Apple Silicon (.dmg) İndir",
      fileName: "zen-lite-macos-aarch64.dmg",
      url: `${RELEASE_BASE}/zen-lite-macos-aarch64.dmg`,
      osKey: "macos",
    },
    macIntel: {
      label: "macOS Intel (.dmg) İndir",
      fileName: "zen-lite-macos-x86_64.dmg",
      url: `${RELEASE_BASE}/zen-lite-macos-x86_64.dmg`,
      osKey: "macos",
    },
    linuxTar: {
      label: "Linux x64 (.tar.xz) İndir",
      fileName: "zen-lite-linux-x86_64.tar.xz",
      url: `${RELEASE_BASE}/zen-lite-linux-x86_64.tar.xz`,
      osKey: "linux",
    },
  };

  function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes < 0) return "";
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
    return `${bytes} B`;
  }

  async function hydrateLatestRelease(detectedAsset, smartCta) {
    try {
      const res = await fetch(LATEST_API_URL, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) return;
      const data = await res.json();
      if (data?.tag_name) {
        document.querySelectorAll("[data-latest-tag]").forEach((el) => {
          el.textContent = data.tag_name;
        });
      }
      const releaseUrl = data?.html_url || LATEST_RELEASE_URL;
      document.querySelectorAll("[data-release-link]").forEach((el) => {
        el.href = releaseUrl;
      });
      const byName = new Map();
      for (const asset of data?.assets || []) {
        if (asset?.name) byName.set(asset.name, asset);
      }
      document.querySelectorAll("[data-asset-name]").forEach((el) => {
        const asset = byName.get(el.getAttribute("data-asset-name"));
        if (!asset) return;
        if (asset.browser_download_url) el.href = asset.browser_download_url;
        const sizeEl = el.querySelector(".size");
        const formatted = formatBytes(asset.size);
        if (sizeEl && formatted) sizeEl.textContent = formatted;
      });
      if (smartCta && detectedAsset) {
        const live = byName.get(detectedAsset.fileName);
        if (live?.browser_download_url) {
          smartCta.href = live.browser_download_url;
        }
      }
    } catch {
      // Offline or GitHub API rate limit: keep releases/latest/download fallback intact.
    }
  }

  function detectPlatformKey() {
    const ua = (navigator.userAgent || "").toLowerCase();
    const plat = (navigator.userAgentData?.platform || navigator.platform || "").toLowerCase();
    if (plat.includes("win") || ua.includes("windows")) return "winExe";
    if (plat.includes("mac") || ua.includes("macintosh")) return "macArm";
    return "linuxTar";
  }

  // Theme Toggle
  const root = document.documentElement;
  function applyTheme(next) {
    root.setAttribute("data-theme", next);
    try {
      localStorage.setItem("zen-lite-theme", next);
    } catch {}
    const btn = document.getElementById("theme-toggle");
    if (btn) {
      btn.setAttribute(
        "aria-label",
        next === "dark" ? "Açık temaya geç" : "Koyu temaya geç"
      );
      btn.setAttribute("title", next === "dark" ? "Açık tema" : "Koyu tema");
    }
  }

  document.addEventListener("DOMContentLoaded", () => {
    const currentTheme = root.getAttribute("data-theme") || "dark";
    applyTheme(currentTheme);

    const themeBtn = document.getElementById("theme-toggle");
    if (themeBtn) {
      themeBtn.addEventListener("click", () => {
        const cur = root.getAttribute("data-theme") || "dark";
        applyTheme(cur === "dark" ? "light" : "dark");
      });
    }

    // Mobile Menu Drawer (includes nav + GitHub + Download CTA)
    const toggle = document.getElementById("nav-toggle");
    const drawer = document.getElementById("nav-drawer");
    if (toggle && drawer) {
      toggle.addEventListener("click", () => {
        const open = drawer.classList.toggle("open");
        toggle.setAttribute("aria-expanded", String(open));
      });
      drawer.querySelectorAll("a").forEach((link) => {
        link.addEventListener("click", () => {
          drawer.classList.remove("open");
          toggle.setAttribute("aria-expanded", "false");
        });
      });
      document.addEventListener("keydown", (ev) => {
        if (ev.key === "Escape" && drawer.classList.contains("open")) {
          drawer.classList.remove("open");
          toggle.setAttribute("aria-expanded", "false");
        }
      });
    }

    // Smart OS Primary CTA + Highlight Card
    const detected = ASSETS[detectPlatformKey()];
    const smartCta = document.getElementById("hero-smart-download");
    if (smartCta && detected) {
      smartCta.href = detected.url;
      smartCta.textContent = `${detected.label} \u2192`;
    }
    const osBadge = document.querySelector(`[data-dl-os="${detected.osKey}"]`);
    if (osBadge) {
      osBadge.classList.add("recommended");
    }
    hydrateLatestRelease(detected, smartCta);

    // Interactive Tab Sleep Toggle on index.html
    const sleepToggle = document.getElementById("toggle-sleep-demo");
    const sleepCard = document.getElementById("mockup-sleep-card");
    if (sleepToggle && sleepCard) {
      let liteOn = true;
      sleepToggle.addEventListener("click", () => {
        liteOn = !liteOn;
        const rows = sleepCard.querySelectorAll("[data-sleepable]");
        rows.forEach((row) => {
          const pill = row.querySelector(".tab-status");
          if (liteOn) {
            row.classList.add("sleeping");
            pill.className = "tab-status tab-status-sleep";
            pill.textContent = "uyuyor";
          } else {
            row.classList.remove("sleeping");
            pill.className = "tab-status tab-status-active";
            pill.textContent = "açık · RAM'de";
          }
        });
        const label = document.getElementById("sleep-state-label");
        if (label) {
          label.textContent = liteOn
            ? "LITE AÇIK · 5/5 BOŞ SEKME UYUYOR"
            : "STANDART · 8/8 SEKME BELLEKTE";
        }
        sleepToggle.textContent = liteOn
          ? "Tüm sekmeleri uyanık göster"
          : "Lite sekme uyutmayı uygula";
      });
    }

    // Copy buttons
    document.querySelectorAll(".copy-btn").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const box = btn.closest(".cmd-box");
        const code = box?.querySelector("pre code")?.textContent || "";
        if (!code) return;
        const orig = btn.textContent;
        try {
          await navigator.clipboard.writeText(code.trim());
          btn.textContent = "Kopyalandı \u2713";
          btn.classList.add("copied");
          setTimeout(() => {
            btn.textContent = orig;
            btn.classList.remove("copied");
          }, 1800);
        } catch {
          btn.textContent = "Seç & Ctrl+C";
          setTimeout(() => {
            btn.textContent = orig;
          }, 1800);
        }
      });
    });

    // OS Filter Tabs on kurulum.html
    const osTabs = document.querySelectorAll("[data-os-tab]");
    const osPanels = document.querySelectorAll("[data-os-panel]");
    if (osTabs.length && osPanels.length) {
      function selectOs(os) {
        osTabs.forEach((b) =>
          b.classList.toggle("active", b.getAttribute("data-os-tab") === os)
        );
        osPanels.forEach((p) => {
          p.hidden = os !== "all" && p.getAttribute("data-os-panel") !== os;
        });
      }
      osTabs.forEach((btn) => {
        btn.addEventListener("click", () => {
          selectOs(btn.getAttribute("data-os-tab"));
        });
      });
      const initial =
        location.hash && ["windows", "macos", "linux"].includes(location.hash.slice(1))
          ? location.hash.slice(1)
          : "all";
      selectOs(initial);
    }
  });
})();
