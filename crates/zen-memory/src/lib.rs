#![forbid(unsafe_code)]

//! Pure Rust process memory telemetry and budget tier logic.

use serde::{Deserialize, Serialize};

const MIB: u64 = 1024 * 1024;
const KIB: u64 = 1024;

/// Memory aggressiveness tier for Zen Browser Lite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MemoryTier {
    /// Balanced low-memory profile (3 min idle timeout, 4 background tabs, 384 MiB budget).
    #[default]
    Lite,
    /// Ultra-low-memory profile (45s idle timeout, 2 background tabs, 192 MiB budget).
    Max,
}

impl MemoryTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lite => "Lite",
            Self::Max => "Max",
        }
    }

    pub fn idle_timeout_secs(self) -> u64 {
        match self {
            Self::Lite => 180,
            Self::Max => 45,
        }
    }

    pub fn soft_budget_bytes(self) -> u64 {
        match self {
            Self::Lite => 384 * MIB,
            Self::Max => 192 * MIB,
        }
    }

    pub fn max_loaded_inactive(self) -> usize {
        match self {
            Self::Lite => 4,
            Self::Max => 2,
        }
    }

    pub fn protect_pinned(self) -> bool {
        match self {
            Self::Lite => true,
            Self::Max => false,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Lite => Self::Max,
            Self::Max => Self::Lite,
        }
    }
}

/// Memory pressure level calculated against the active [`MemoryTier`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MemoryPressure {
    Normal,
    Elevated,
    Critical,
}

impl MemoryPressure {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Elevated => "Elevated",
            Self::Critical => "Critical",
        }
    }
}

/// Snapshot of current browser process memory usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MemorySnapshot {
    pub rss_bytes: u64,
    pub pss_bytes: Option<u64>,
    pub shared_bytes: Option<u64>,
    pub private_dirty_bytes: Option<u64>,
}

impl MemorySnapshot {
    /// Returns PSS if available (Linux `/proc/self/smaps_rollup`), otherwise RSS.
    pub fn effective_bytes(&self) -> u64 {
        self.pss_bytes.unwrap_or(self.rss_bytes)
    }

    /// Evaluates pressure relative to the active [`MemoryTier`] soft RAM budget.
    pub fn pressure(&self, tier: MemoryTier) -> MemoryPressure {
        let used = self.effective_bytes();
        let budget = tier.soft_budget_bytes();
        if used >= budget {
            MemoryPressure::Critical
        } else if used * 4 >= budget * 3 {
            MemoryPressure::Elevated
        } else {
            MemoryPressure::Normal
        }
    }

    /// Captures live memory stats for the current process without `unsafe` or FFI.
    pub fn capture() -> Self {
        #[cfg(target_os = "linux")]
        {
            if let Ok(content) = std::fs::read_to_string("/proc/self/smaps_rollup")
                && let Some(snap) = parse_smaps_rollup(&content)
            {
                return snap;
            }
            if let Ok(content) = std::fs::read_to_string("/proc/self/statm")
                && let Some(snap) = parse_statm(&content, 4096)
            {
                return snap;
            }
            Self::default()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Self::default()
        }
    }
}

/// Parses Linux `/proc/<pid>/smaps_rollup` content into a [`MemorySnapshot`].
pub fn parse_smaps_rollup(content: &str) -> Option<MemorySnapshot> {
    let mut rss_kb: Option<u64> = None;
    let mut pss_kb: Option<u64> = None;
    let mut shared_clean_kb: u64 = 0;
    let mut shared_dirty_kb: u64 = 0;
    let mut has_shared = false;
    let mut private_dirty_kb: Option<u64> = None;

    for line in content.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let Some(val_kb) = rest
            .split_whitespace()
            .next()
            .and_then(|num| num.parse::<u64>().ok())
        else {
            continue;
        };

        match key.trim() {
            "Rss" => rss_kb = Some(val_kb),
            "Pss" => pss_kb = Some(val_kb),
            "Shared_Clean" => {
                shared_clean_kb = val_kb;
                has_shared = true;
            }
            "Shared_Dirty" => {
                shared_dirty_kb = val_kb;
                has_shared = true;
            }
            "Private_Dirty" => private_dirty_kb = Some(val_kb),
            _ => {}
        }
    }

    let rss_bytes = rss_kb? * KIB;
    Some(MemorySnapshot {
        rss_bytes,
        pss_bytes: pss_kb.map(|v| v * KIB),
        shared_bytes: has_shared.then_some((shared_clean_kb + shared_dirty_kb) * KIB),
        private_dirty_bytes: private_dirty_kb.map(|v| v * KIB),
    })
}

/// Parses Linux `/proc/<pid>/statm` (`size resident shared text lib data dt`) using `page_size`.
pub fn parse_statm(content: &str, page_size: u64) -> Option<MemorySnapshot> {
    let mut fields = content.split_whitespace();
    let _total_pages: u64 = fields.next()?.parse().ok()?;
    let resident_pages: u64 = fields.next()?.parse().ok()?;
    let shared_pages: Option<u64> = fields.next().and_then(|s| s.parse().ok());

    Some(MemorySnapshot {
        rss_bytes: resident_pages * page_size,
        pss_bytes: None,
        shared_bytes: shared_pages.map(|p| p * page_size),
        private_dirty_bytes: None,
    })
}

/// Formats a byte count into a concise human-readable string (`42.5 MB`, `812 KB`, `512 B`).
pub fn format_bytes(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB_F: f64 = 1024.0 * 1024.0;
    const KIB_F: f64 = 1024.0;

    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GB", b / GIB)
    } else if b >= MIB_F {
        format!("{:.1} MB", b / MIB_F)
    } else if b >= KIB_F {
        format!("{:.0} KB", b / KIB_F)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_SMAPS_ROLLUP: &str = "\
7f1234000000-7fff98000000 ---p 00000000 00:00 0                          [rollup]
Rss:               49152 kB
Pss:               32768 kB
Pss_Dirty:         24576 kB
Pss_Anon:          22000 kB
Pss_File:           8192 kB
Shared_Clean:      12288 kB
Shared_Dirty:       2048 kB
Private_Clean:     10240 kB
Private_Dirty:     24576 kB
Referenced:        40000 kB
Anonymous:         22000 kB
";

    #[test]
    fn parses_smaps_rollup_accurately() {
        let snap = parse_smaps_rollup(SAMPLE_SMAPS_ROLLUP).expect("valid smaps_rollup");
        assert_eq!(snap.rss_bytes, 49152 * KIB);
        assert_eq!(snap.pss_bytes, Some(32768 * KIB));
        assert_eq!(snap.shared_bytes, Some((12288 + 2048) * KIB));
        assert_eq!(snap.private_dirty_bytes, Some(24576 * KIB));
        assert_eq!(snap.effective_bytes(), 32768 * KIB);
    }

    #[test]
    fn parses_statm_fallback() {
        let snap = parse_statm("120000 10000 2500 500 0 8000 0", 4096).expect("valid statm");
        assert_eq!(snap.rss_bytes, 10000 * 4096);
        assert_eq!(snap.pss_bytes, None);
        assert_eq!(snap.shared_bytes, Some(2500 * 4096));
    }

    #[test]
    fn formats_bytes_human_readably() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(812 * KIB), "812 KB");
        assert_eq!(format_bytes(42 * MIB + 512 * KIB), "42.5 MB");
        assert_eq!(format_bytes(2 * 1024 * MIB), "2.00 GB");
    }

    #[test]
    fn evaluates_memory_pressure_thresholds() {
        let low = MemorySnapshot {
            rss_bytes: 100 * MIB,
            pss_bytes: Some(80 * MIB),
            ..Default::default()
        };
        assert_eq!(low.pressure(MemoryTier::Lite), MemoryPressure::Normal);
        assert_eq!(low.pressure(MemoryTier::Max), MemoryPressure::Normal);

        let elevated_max = MemorySnapshot {
            rss_bytes: 180 * MIB,
            pss_bytes: Some(150 * MIB),
            ..Default::default()
        };
        assert_eq!(
            elevated_max.pressure(MemoryTier::Lite),
            MemoryPressure::Normal
        );
        assert_eq!(
            elevated_max.pressure(MemoryTier::Max),
            MemoryPressure::Elevated
        );

        let critical_max = MemorySnapshot {
            rss_bytes: 220 * MIB,
            pss_bytes: Some(192 * MIB),
            ..Default::default()
        };
        assert_eq!(
            critical_max.pressure(MemoryTier::Max),
            MemoryPressure::Critical
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn live_capture_returns_nonzero_rss_on_linux() {
        let snap = MemorySnapshot::capture();
        assert!(snap.rss_bytes > 0);
    }
}
