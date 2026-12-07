#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
"""Reproducible Linux PSS/RSS comparison: Stock Zen defaults vs Zen Browser Lite."""

from __future__ import annotations

import argparse
from collections import defaultdict
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time

STOCK_USER_JS = """\
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("datareporting.policy.firstRunURL", "");
user_pref("zen.welcome-screen.seen", true);
user_pref("dom.disable_open_during_load", false);
user_pref("dom.popup_maximum", 32);
user_pref("browser.link.open_newwindow", 3);
user_pref("dom.ipc.processPrelaunch.enabled", true);
user_pref("dom.ipc.processCount.webIsolated", 4);
user_pref("dom.ipc.keepProcessesAlive.web", 1);
user_pref("dom.ipc.keepProcessesAlive.webIsolated.perOrigin", 1);
user_pref("dom.ipc.keepProcessesAlive.privilegedabout", 1);
user_pref("zenlite.unloader.enabled", false);
user_pref("browser.cache.memory.capacity", -1);
user_pref("image.mem.surfacecache.max_size_kb", 2097152);
user_pref("media.memory_caches_combined_limit_kb", 524288);
user_pref("browser.sessionhistory.max_total_viewers", -1);
user_pref("javascript.options.mem.high_water_mark", 128);
user_pref("browser.newtab.preload", true);
user_pref("network.prefetch-next", true);
user_pref("network.dns.disablePrefetch", false);
user_pref("browser.tabs.unloadOnLowMemory", false);
"""

LITE_USER_JS = """\
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("datareporting.policy.firstRunURL", "");
user_pref("zen.welcome-screen.seen", true);
user_pref("dom.disable_open_during_load", false);
user_pref("dom.popup_maximum", 32);
user_pref("browser.link.open_newwindow", 3);
"""


def make_page_html(
    tab_index: int, tab_mb: int, extra_urls: list[str] | None = None
) -> bytes:
    open_script = (
        f"for (const u of {json.dumps(extra_urls)}) {{ window.open(u, '_blank'); }}"
        if extra_urls
        else ""
    )
    items = "".join(
        f'<div class="cell" data-idx="{i}">Tab {tab_index} node #{i} · Zen Lite benchmark payload</div>'
        for i in range(2000)
    )
    svg_rects = "".join(
        f'<rect x="{(i * 17) % 760}" y="{(i * 13) % 180}" width="24" height="14" rx="3" fill="hsl({(i * 29 + tab_index * 40) % 360} 70% 55%)" opacity="0.75"/>'
        for i in range(120)
    )
    html = f"""<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Origin {tab_index} · Zen Memory Benchmark</title>
  <style>
    body {{ font-family: system-ui, sans-serif; margin: 16px; background: #18181b; color: #f4f4f5; }}
    .grid {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }}
    .cell {{ padding: 4px 6px; border: 1px solid #3f3f46; border-radius: 4px; font-size: 11px; }}
  </style>
</head>
<body>
  <h1>Heavy Tab #{tab_index}</h1>
  <canvas id="c" width="1024" height="512"></canvas>
  <svg width="800" height="200" viewBox="0 0 800 200">{svg_rects}</svg>
  <div class="grid">{items}</div>
  <script>
    {open_script}
    const buf = new Uint8Array({tab_mb} * 1024 * 1024);
    for (let i = 0; i < buf.length; i += 4096) {{
      buf[i] = (i + {tab_index}) & 0xff;
    }}
    window.__zenBenchBuf = buf;
    window.__zenBenchObjs = Array.from({{ length: 8000 }}, (_, i) => ({{
      id: i,
      origin: {tab_index},
      label: `row-${{i}}-${{i * 7}}`,
    }}));
    const canvas = document.getElementById("c");
    const ctx = canvas.getContext("2d");
    for (let i = 0; i < 600; i++) {{
      ctx.fillStyle = `hsl(${{(i * 19 + {tab_index} * 37) % 360}}, 75%, 52%)`;
      ctx.fillRect((i * 23) % 980, (i * 11) % 480, 40, 30);
    }}
  </script>
</body>
</html>
"""
    return html.encode("utf-8")


class OriginServer:
    def __init__(self, payload: bytes, host: str = "127.0.0.1") -> None:
        self.payload = payload
        self.host = host

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self_inner) -> None:
                self_inner.send_response(200)
                self_inner.send_header("Content-Type", "text/html; charset=utf-8")
                self_inner.send_header("Content-Length", str(len(payload)))
                self_inner.end_headers()
                self_inner.wfile.write(payload)

            def log_message(self_inner, fmt: str, *args: object) -> None:
                return

        self.server = ThreadingHTTPServer((self.host, 0), Handler)
        self.port = self.server.server_address[1]
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def start(self) -> str:
        self.thread.start()
        return f"http://{self.host}:{self.port}/"

    def stop(self) -> None:
        self.server.shutdown()
        self.server.server_close()


def collect_descendant_pids(root_pid: int) -> list[int]:
    children: dict[int, list[int]] = defaultdict(list)
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        try:
            stat = Path(f"/proc/{pid}/stat").read_text(encoding="utf-8", errors="replace")
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
        rparen = stat.rfind(")")
        if rparen == -1:
            continue
        fields = stat[rparen + 2 :].split()
        if len(fields) < 2:
            continue
        try:
            ppid = int(fields[1])
        except ValueError:
            continue
        children[ppid].append(pid)

    seen: set[int] = set()
    queue = [root_pid]
    result: list[int] = []
    while queue:
        cur = queue.pop(0)
        if cur in seen or not os.path.exists(f"/proc/{cur}"):
            continue
        seen.add(cur)
        result.append(cur)
        queue.extend(children.get(cur, []))
    return result


def measure_tree_memory(root_pid: int) -> dict[str, float | int]:
    pids = collect_descendant_pids(root_pid)
    total_pss_kb = 0
    total_swap_pss_kb = 0
    total_rss_kb = 0
    counted = 0

    for pid in pids:
        smaps = Path(f"/proc/{pid}/smaps_rollup")
        try:
            text = smaps.read_text(encoding="utf-8", errors="replace")
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
        pss_kb = 0
        swap_pss_kb = 0
        rss_kb = 0
        for line in text.splitlines():
            if line.startswith("Pss:"):
                pss_kb = int(line.split()[1])
            elif line.startswith("SwapPss:"):
                swap_pss_kb = int(line.split()[1])
            elif line.startswith("Rss:"):
                rss_kb = int(line.split()[1])
        total_pss_kb += pss_kb
        total_swap_pss_kb += swap_pss_kb
        total_rss_kb += rss_kb
        counted += 1

    return {
        "processes": counted,
        "total_mb": round((total_pss_kb + total_swap_pss_kb) / 1024.0, 1),
        "pss_mb": round(total_pss_kb / 1024.0, 1),
        "swap_pss_mb": round(total_swap_pss_kb / 1024.0, 1),
        "rss_mb": round(total_rss_kb / 1024.0, 1),
    }


def detect_binary(cli_value: str | None) -> Path:
    if cli_value:
        p = Path(cli_value).expanduser().resolve()
        if not p.is_file():
            raise FileNotFoundError(f"Browser binary not found: {p}")
        return p

    candidates = [
        Path(shutil.which("zen-lite") or ""),
        Path(shutil.which("zen") or ""),
        Path("~/.local/opt/zen-lite/zen").expanduser(),
    ]
    for cand in candidates:
        if str(cand) and cand.is_file():
            return cand.resolve()
    raise FileNotFoundError("Could not locate Zen binary; pass --binary <path>")


def run_profile_bench(
    binary: Path,
    opener_url: str,
    user_js_text: str,
    label: str,
    t_loaded: int,
    t_idle: int,
) -> dict:
    with tempfile.TemporaryDirectory(prefix=f"zen-bench-{label}-") as tmp_dir:
        prof_dir = Path(tmp_dir) / "profile"
        prof_dir.mkdir(parents=True, exist_ok=True)
        (prof_dir / "user.js").write_text(user_js_text, encoding="utf-8")

        env = os.environ.copy()
        env["MOZ_HEADLESS"] = "1"
        env["MOZ_DISABLE_AUTO_SAFE_MODE"] = "1"

        proc = subprocess.Popen(
            [str(binary), "--headless", "--no-remote", "--profile", str(prof_dir), opener_url],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        try:
            start = time.monotonic()
            while time.monotonic() - start < t_loaded:
                if proc.poll() is not None:
                    raise RuntimeError(f"{label} browser exited early with code {proc.returncode}")
                time.sleep(1.0)
            snap_loaded = measure_tree_memory(proc.pid)

            while time.monotonic() - start < t_idle:
                if proc.poll() is not None:
                    raise RuntimeError(f"{label} browser exited early with code {proc.returncode}")
                time.sleep(1.0)
            snap_idle = measure_tree_memory(proc.pid)
        finally:
            try:
                pgid = os.getpgid(proc.pid)
                os.killpg(pgid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                proc.wait(timeout=8)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait(timeout=5)

        return {
            "label": label,
            f"t{t_loaded}": snap_loaded,
            f"t{t_idle}": snap_idle,
        }


def pct_delta(lite_val: float, stock_val: float) -> float:
    if stock_val <= 0:
        return 0.0
    return round(((lite_val - stock_val) / stock_val) * 100.0, 1)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=None, help="Path to Zen executable")
    parser.add_argument("--tabs", type=int, default=16, help="Number of distinct origin tabs (1..250, default: 16)")
    parser.add_argument("--tab-mb", type=int, default=8, help="Committed JS payload MiB per tab (default: 8)")
    parser.add_argument("--loaded-at", type=int, default=25, help="Seconds for loaded snapshot (default: 25)")
    parser.add_argument("--idle-at", type=int, default=95, help="Seconds for post-sweep snapshot (default: 95)")
    parser.add_argument(
        "--lite-after-sec",
        type=int,
        default=None,
        help="Optional override for zenlite.unloader.after-seconds in Lite benchmark profile",
    )
    parser.add_argument(
        "--lite-check-sec",
        type=int,
        default=None,
        help="Optional override for zenlite.unloader.check-seconds in Lite benchmark profile",
    )
    args = parser.parse_args()

    if not sys.platform.startswith("linux"):
        sys.stderr.write("Error: scripts/bench_memory_compare.py requires Linux /proc/<pid>/smaps_rollup.\n")
        return 1
    if not (1 <= args.tabs <= 250):
        sys.stderr.write("Error: --tabs must be between 1 and 250.\n")
        return 1

    lite_user_js = LITE_USER_JS
    if args.lite_after_sec is not None:
        lite_user_js += f'user_pref("zenlite.unloader.after-seconds", {args.lite_after_sec});\n'
    if args.lite_check_sec is not None:
        lite_user_js += f'user_pref("zenlite.unloader.check-seconds", {args.lite_check_sec});\n'

    binary = detect_binary(args.binary)
    servers: list[OriginServer] = []
    leaf_urls: list[str] = []
    try:
        for i in range(2, args.tabs + 1):
            srv = OriginServer(make_page_html(i, args.tab_mb), host=f"127.0.0.{i}")
            leaf_urls.append(srv.start())
            servers.append(srv)

        opener_srv = OriginServer(
            make_page_html(1, args.tab_mb, extra_urls=leaf_urls), host="127.0.0.1"
        )
        opener_url = opener_srv.start()
        servers.append(opener_srv)

        stock = run_profile_bench(
            binary, opener_url, STOCK_USER_JS, "stock", args.loaded_at, args.idle_at
        )
        lite = run_profile_bench(
            binary, opener_url, lite_user_js, "lite", args.loaded_at, args.idle_at
        )
    finally:
        for srv in servers:
            srv.stop()

    k1 = f"t{args.loaded_at}"
    k2 = f"t{args.idle_at}"
    s1, l1 = stock[k1], lite[k1]
    s2, l2 = stock[k2], lite[k2]

    summary = {
        "binary": str(binary),
        "tabs": args.tabs,
        "tab_mb": args.tab_mb,
        "loaded_sec": args.loaded_at,
        "idle_sec": args.idle_at,
        "lite_after_sec": args.lite_after_sec,
        "lite_check_sec": args.lite_check_sec,
        "stock": stock,
        "lite": lite,
        "delta_pct": {
            k1: {
                "total": pct_delta(l1["total_mb"], s1["total_mb"]),
                "pss": pct_delta(l1["pss_mb"], s1["pss_mb"]),
                "rss": pct_delta(l1["rss_mb"], s1["rss_mb"]),
            },
            k2: {
                "total": pct_delta(l2["total_mb"], s2["total_mb"]),
                "pss": pct_delta(l2["pss_mb"], s2["pss_mb"]),
                "rss": pct_delta(l2["rss_mb"], s2["rss_mb"]),
            },
        },
    }

    print("### Markdown Summary")
    print(
        f"| Snapshot ({args.tabs} distinct Fission sites 127.0.0.1..{args.tabs}, {args.tab_mb} MiB/tab, headless) | Stock Zen defaults | Zen Browser Lite defaults | Delta |"
    )
    print("| --- | ---: | ---: | ---: |")
    print(
        f"| T={args.loaded_at}s loaded (PSS+SwapPss / RSS / procs) | "
        f"{s1['total_mb']} MiB ({s1['pss_mb']}+{s1['swap_pss_mb']}) / {s1['rss_mb']} MiB ({s1['processes']}) | "
        f"{l1['total_mb']} MiB ({l1['pss_mb']}+{l1['swap_pss_mb']}) / {l1['rss_mb']} MiB ({l1['processes']}) | "
        f"{summary['delta_pct'][k1]['total']:+.1f}% total |"
    )
    print(
        f"| T={args.idle_at}s idle + unloader sweep (PSS+SwapPss / RSS / procs) | "
        f"{s2['total_mb']} MiB ({s2['pss_mb']}+{s2['swap_pss_mb']}) / {s2['rss_mb']} MiB ({s2['processes']}) | "
        f"{l2['total_mb']} MiB ({l2['pss_mb']}+{l2['swap_pss_mb']}) / {l2['rss_mb']} MiB ({l2['processes']}) | "
        f"{summary['delta_pct'][k2]['total']:+.1f}% total |"
    )
    if args.lite_after_sec is not None or args.lite_check_sec is not None:
        print(
            f"\n*(Lite unloader timing override: after={args.lite_after_sec}s, check={args.lite_check_sec}s)*"
        )
    print("\n### JSON Summary")
    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
