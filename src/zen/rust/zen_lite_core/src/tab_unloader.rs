// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Tab unloading protection policy and Linux `/proc/self/smaps_rollup` memory parser.

#![forbid(unsafe_code)]

pub const FLAG_UNLOADED: u32 = 1 << 0;
pub const FLAG_SELECTED: u32 = 1 << 1;
pub const FLAG_CLOSING: u32 = 1 << 2;
pub const FLAG_GLANCE: u32 = 1 << 3;
pub const FLAG_EMPTY: u32 = 1 << 4;
pub const FLAG_BUSY: u32 = 1 << 5;
pub const FLAG_SOUND_PLAYING: u32 = 1 << 6;
pub const FLAG_SHARING: u32 = 1 << 7;
pub const FLAG_PIP: u32 = 1 << 8;
pub const FLAG_PINNED: u32 = 1 << 9;
pub const FLAG_ESSENTIAL: u32 = 1 << 10;
pub const FLAG_ACTIVE_DOCSHELL: u32 = 1 << 11;
pub const FLAG_UNDISCARDABLE: u32 = 1 << 12;
pub const FLAG_ZEN_MODE_ACTIVE: u32 = 1 << 13;

const ALWAYS_PROTECTED_MASK: u32 = FLAG_UNLOADED
    | FLAG_SELECTED
    | FLAG_CLOSING
    | FLAG_GLANCE
    | FLAG_EMPTY
    | FLAG_BUSY
    | FLAG_SOUND_PLAYING
    | FLAG_SHARING
    | FLAG_PIP
    | FLAG_ACTIVE_DOCSHELL
    | FLAG_UNDISCARDABLE
    | FLAG_ZEN_MODE_ACTIVE;

const PINNED_MASK: u32 = FLAG_PINNED | FLAG_ESSENTIAL;

pub const PRESSURE_NORMAL: u8 = 0;
pub const PRESSURE_SOFT: u8 = 1;
pub const PRESSURE_HARD: u8 = 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProcessMemoryKb {
    pub rss_kb: u64,
    pub pss_kb: u64,
    pub swap_pss_kb: u64,
}

/// Determine whether a background tab is safe and eligible for timed unloading.
pub const fn should_unload_tab(
    flags: u32,
    idle_ms: u64,
    threshold_ms: u64,
    include_pinned: bool,
) -> bool {
    if (flags & ALWAYS_PROTECTED_MASK) != 0 {
        return false;
    }
    if !include_pinned && (flags & PINNED_MASK) != 0 {
        return false;
    }
    idle_ms >= threshold_ms
}

/// Classify total browser memory usage against soft and hard KiB budgets.
pub const fn memory_pressure_level(total_kb: u64, soft_budget_kb: u64, hard_budget_kb: u64) -> u8 {
    if total_kb == 0 {
        return PRESSURE_NORMAL;
    }
    if hard_budget_kb > 0 && total_kb >= hard_budget_kb {
        return PRESSURE_HARD;
    }
    if soft_budget_kb > 0 && total_kb >= soft_budget_kb {
        return PRESSURE_SOFT;
    }
    PRESSURE_NORMAL
}

const fn clamp_scaled_threshold(scaled_ms: u64, floor_ms: u64, base_ms: u64) -> u64 {
    let floored = if scaled_ms < floor_ms {
        floor_ms
    } else {
        scaled_ms
    };
    if floored > base_ms {
        base_ms
    } else {
        floored
    }
}

/// Shorten the idle unload threshold under soft or hard memory pressure.
pub const fn effective_idle_threshold_ms(
    base_threshold_ms: u64,
    total_kb: u64,
    soft_budget_kb: u64,
    hard_budget_kb: u64,
) -> u64 {
    match memory_pressure_level(total_kb, soft_budget_kb, hard_budget_kb) {
        PRESSURE_HARD => clamp_scaled_threshold(base_threshold_ms / 10, 15_000, base_threshold_ms),
        PRESSURE_SOFT => clamp_scaled_threshold(base_threshold_ms / 3, 30_000, base_threshold_ms),
        _ => base_threshold_ms,
    }
}

/// Determine whether a background tab should be evicted due to live-tab cap or hard pressure.
#[allow(clippy::too_many_arguments)]
pub const fn should_unload_for_budget(
    flags: u32,
    idle_ms: u64,
    min_idle_ms: u64,
    include_pinned: bool,
    live_eligible_count: u32,
    max_live_tabs: u32,
    pressure_level: u8,
) -> bool {
    if (flags & ALWAYS_PROTECTED_MASK) != 0 {
        return false;
    }
    if !include_pinned && (flags & PINNED_MASK) != 0 {
        return false;
    }
    if idle_ms < min_idle_ms {
        return false;
    }
    (max_live_tabs > 0 && live_eligible_count > max_live_tabs) || pressure_level >= PRESSURE_HARD
}

/// Determine whether Gecko should run a heap/GC/CC compaction sweep after a tick.
pub const fn should_minimize_memory(
    discarded_count: u32,
    pressure_level: u8,
    elapsed_since_last_ms: u64,
    cooldown_ms: u64,
) -> bool {
    if elapsed_since_last_ms < cooldown_ms {
        return false;
    }
    discarded_count > 0 || pressure_level >= PRESSURE_SOFT
}

/// Parse RSS, PSS, and SwapPss (in KiB) from `/proc/<pid>/smaps_rollup` text.
pub fn parse_smaps_rollup_kb(content: &str) -> ProcessMemoryKb {
    let mut mem = ProcessMemoryKb::default();
    for line in content.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let value = rest
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        match key {
            "Rss" => mem.rss_kb = value,
            "Pss" => mem.pss_kb = value,
            "SwapPss" => mem.swap_pss_kb = value,
            _ => {}
        }
    }
    mem
}

/// Extract the parent PID (`ppid`) from `/proc/<pid>/stat` contents.
pub fn parse_stat_ppid(stat_content: &str) -> Option<u32> {
    let (_, after_comm) = stat_content.rsplit_once(')')?;
    let mut fields = after_comm.split_whitespace();
    let _state = fields.next()?;
    fields.next()?.parse::<u32>().ok()
}

/// Collect `root_pid` and all descendant PIDs from `(pid, ppid)` pairs without duplicates.
pub fn collect_descendant_pids(root_pid: u32, pid_to_ppid: &[(u32, u32)]) -> Vec<u32> {
    let mut pids = vec![root_pid];
    loop {
        let mut added = false;
        for &(pid, ppid) in pid_to_ppid {
            if pid != ppid && pids.contains(&ppid) && !pids.contains(&pid) {
                pids.push(pid);
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    pids.sort_unstable();
    pids
}

/// Read current process memory statistics from `/proc/self/smaps_rollup` on Linux.
#[cfg(target_os = "linux")]
pub fn read_self_memory_kb() -> ProcessMemoryKb {
    std::fs::read_to_string("/proc/self/smaps_rollup")
        .map(|s| parse_smaps_rollup_kb(&s))
        .unwrap_or_default()
}

/// Non-Linux platforms return zeroed metrics from this helper until OS-native
/// process memory introspection is wired up; Firefox's own low-memory monitor
/// handles Windows and macOS pressure notifications directly.
#[cfg(not(target_os = "linux"))]
pub fn read_self_memory_kb() -> ProcessMemoryKb {
    ProcessMemoryKb::default()
}

/// Sum RSS, PSS, and SwapPss across the current process and all descendants on Linux.
#[cfg(target_os = "linux")]
pub fn read_browser_tree_memory_kb() -> ProcessMemoryKb {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return read_self_memory_kb();
    };
    let mut pairs = Vec::new();
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            if let Some(ppid) = parse_stat_ppid(&stat) {
                pairs.push((pid, ppid));
            }
        }
    }
    let tree = collect_descendant_pids(std::process::id(), &pairs);
    let mut total = ProcessMemoryKb::default();
    for pid in tree {
        if let Ok(smaps) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
            let m = parse_smaps_rollup_kb(&smaps);
            total.rss_kb = total.rss_kb.saturating_add(m.rss_kb);
            total.pss_kb = total.pss_kb.saturating_add(m.pss_kb);
            total.swap_pss_kb = total.swap_pss_kb.saturating_add(m.swap_pss_kb);
        }
    }
    if total.rss_kb == 0 && total.pss_kb == 0 {
        return read_self_memory_kb();
    }
    total
}

/// Non-Linux builds use JS `ChromeUtils.requestProcInfo()` as tree-memory source.
#[cfg(not(target_os = "linux"))]
pub fn read_browser_tree_memory_kb() -> ProcessMemoryKb {
    ProcessMemoryKb::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unloader_respects_all_protection_flags() {
        let protected = [
            FLAG_UNLOADED,
            FLAG_SELECTED,
            FLAG_CLOSING,
            FLAG_GLANCE,
            FLAG_EMPTY,
            FLAG_BUSY,
            FLAG_SOUND_PLAYING,
            FLAG_SHARING,
            FLAG_PIP,
            FLAG_ACTIVE_DOCSHELL,
            FLAG_UNDISCARDABLE,
            FLAG_ZEN_MODE_ACTIVE,
        ];
        for flag in protected {
            assert!(!should_unload_tab(flag, 900_000, 600_000, true));
        }

        assert!(!should_unload_tab(FLAG_PINNED, 900_000, 600_000, false));
        assert!(!should_unload_tab(FLAG_ESSENTIAL, 900_000, 600_000, false));
        assert!(should_unload_tab(FLAG_PINNED, 900_000, 600_000, true));
        assert!(should_unload_tab(FLAG_ESSENTIAL, 900_000, 600_000, true));

        assert!(!should_unload_tab(0, 599_999, 600_000, false));
        assert!(should_unload_tab(0, 600_000, 600_000, false));
    }

    #[test]
    fn parses_smaps_rollup_values() {
        let sample = "\
7f0012340000-7f0012350000 ---p 00000000 00:00 0                          [rollup]
Rss:               92416 kB
Pss:               61204 kB
Pss_Dirty:         34120 kB
SwapPss:             512 kB
";
        assert_eq!(
            parse_smaps_rollup_kb(sample),
            ProcessMemoryKb {
                rss_kb: 92416,
                pss_kb: 61204,
                swap_pss_kb: 512,
            }
        );
    }

    #[test]
    fn parses_proc_stat_ppid_and_collects_descendants() {
        assert_eq!(
            parse_stat_ppid("3344 (Isolated Web Co) S 2266 1864 1864 0 -1"),
            Some(2266)
        );
        assert_eq!(
            parse_stat_ppid("999 (foo (bar) baz) R 1864 1864 0"),
            Some(1864)
        );
        assert_eq!(parse_stat_ppid("malformed"), None);

        let pairs = vec![
            (1864, 1),
            (2266, 1864),
            (3344, 2266),
            (2890, 1864),
            (9999, 1),
            // Cycle should still terminate cleanly without duplicates.
            (5001, 5002),
            (5002, 5001),
            (5003, 5001),
        ];
        assert_eq!(
            collect_descendant_pids(1864, &pairs),
            vec![1864, 2266, 2890, 3344]
        );
        assert_eq!(
            collect_descendant_pids(5001, &pairs),
            vec![5001, 5002, 5003]
        );
    }

    #[test]
    fn pressure_levels_and_adaptive_thresholds() {
        let soft = 650 * 1024;
        let hard = 1000 * 1024;

        assert_eq!(memory_pressure_level(0, soft, hard), PRESSURE_NORMAL);
        assert_eq!(memory_pressure_level(soft - 1, soft, hard), PRESSURE_NORMAL);
        assert_eq!(memory_pressure_level(soft, soft, hard), PRESSURE_SOFT);
        assert_eq!(memory_pressure_level(hard, soft, hard), PRESSURE_HARD);

        assert_eq!(
            effective_idle_threshold_ms(300_000, soft - 1, soft, hard),
            300_000
        );
        assert_eq!(
            effective_idle_threshold_ms(300_000, soft, soft, hard),
            100_000
        );
        assert_eq!(
            effective_idle_threshold_ms(300_000, hard, soft, hard),
            30_000
        );
        // Never clamps above base_threshold_ms for short custom thresholds.
        assert_eq!(
            effective_idle_threshold_ms(20_000, soft, soft, hard),
            20_000
        );
        assert_eq!(
            effective_idle_threshold_ms(20_000, hard, soft, hard),
            15_000
        );
        assert_eq!(
            effective_idle_threshold_ms(10_000, hard, soft, hard),
            10_000
        );
    }

    #[test]
    fn budget_unloading_and_compaction_policies() {
        assert!(!should_unload_for_budget(
            FLAG_SELECTED,
            120_000,
            30_000,
            true,
            10,
            4,
            PRESSURE_HARD
        ));
        assert!(!should_unload_for_budget(
            FLAG_PINNED,
            120_000,
            30_000,
            false,
            10,
            4,
            PRESSURE_HARD
        ));
        assert!(!should_unload_for_budget(
            0,
            29_999,
            30_000,
            false,
            10,
            4,
            PRESSURE_HARD
        ));
        assert!(should_unload_for_budget(
            0,
            30_000,
            30_000,
            false,
            5,
            4,
            PRESSURE_NORMAL
        ));
        assert!(!should_unload_for_budget(
            0,
            30_000,
            30_000,
            false,
            4,
            4,
            PRESSURE_NORMAL
        ));
        assert!(should_unload_for_budget(
            0,
            30_000,
            30_000,
            false,
            2,
            4,
            PRESSURE_HARD
        ));

        assert!(!should_minimize_memory(2, PRESSURE_HARD, 119_999, 120_000));
        assert!(!should_minimize_memory(
            0,
            PRESSURE_NORMAL,
            120_000,
            120_000
        ));
        assert!(should_minimize_memory(1, PRESSURE_NORMAL, 120_000, 120_000));
        assert!(should_minimize_memory(0, PRESSURE_SOFT, 120_000, 120_000));
    }
}
