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
}
