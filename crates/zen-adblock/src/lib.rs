#![forbid(unsafe_code)]

//! Pure Rust ad and tracker blocking powered by Brave's `adblock` engine.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use url::Url;

const MAX_RECENT_BLOCKED: usize = 25;

/// Curated EasyList & EasyPrivacy rules compiled cleanly at startup in pure Rust.
pub const BUILTIN_RULES: &[&str] = &[
    // Google Ads & Analytics
    "||doubleclick.net^",
    "||g.doubleclick.net^",
    "||googleads.g.doubleclick.net^",
    "||ad.doubleclick.net^",
    "||stats.g.doubleclick.net^",
    "||googlesyndication.com^",
    "||pagead2.googlesyndication.com^",
    "||tpc.googlesyndication.com^",
    "||googleadservices.com^",
    "||www.googleadservices.com^",
    "||googletagmanager.com^",
    "||www.googletagmanager.com^",
    "||google-analytics.com^",
    "||www.google-analytics.com^",
    "||ssl.google-analytics.com^",
    "||analytics.google.com^",
    "||adservice.google.com^",
    "||fundingchoicesmessages.google.com^",
    // Meta / Facebook / Instagram
    "||connect.facebook.net^",
    "||facebook.com/tr^",
    "||www.facebook.com/tr^",
    "||pixel.facebook.com^",
    "||an.facebook.com^",
    // TikTok / ByteDance
    "||analytics.tiktok.com^",
    "||ads.tiktok.com^",
    "||business-api.tiktok.com^",
    // X / Twitter
    "||ads-twitter.com^",
    "||static.ads-twitter.com^",
    "||analytics.twitter.com^",
    "||t.co/i/adsct^",
    // Microsoft / LinkedIn / Bing
    "||clarity.ms^",
    "||www.clarity.ms^",
    "||bat.bing.com^",
    "||c.bing.com^",
    "||ads.linkedin.com^",
    "||px.ads.linkedin.com^",
    "||snap.licdn.com^",
    // Amazon / Retail Media
    "||amazon-adsystem.com^",
    "||aax.amazon-adsystem.com^",
    "||fls-na.amazon-adsystem.com^",
    "||assoc-amazon.com^",
    // Content Recommendation & Native Ads
    "||taboola.com^",
    "||cdn.taboola.com^",
    "||trc.taboola.com^",
    "||outbrain.com^",
    "||widgets.outbrain.com^",
    "||mgid.com^",
    "||revcontent.com^",
    "||zergnet.com^",
    // Programmatic Ad Exchanges & SSPs
    "||adnxs.com^",
    "||ib.adnxs.com^",
    "||criteo.com^",
    "||static.criteo.net^",
    "||gum.criteo.com^",
    "||pubmatic.com^",
    "||ads.pubmatic.com^",
    "||rubiconproject.com^",
    "||fastlane.rubiconproject.com^",
    "||openx.net^",
    "||adsrvr.org^",
    "||match.adsrvr.org^",
    "||casalemedia.com^",
    "||htlb.casalemedia.com^",
    "||bidswitch.net^",
    "||sharethrough.com^",
    "||indexww.com^",
    "||33across.com^",
    "||smartadserver.com^",
    "||lijit.com^",
    "||sovrn.com^",
    "||triplelift.com^",
    "||mediavine.com^",
    "||adthrive.com^",
    "||ezoic.net^",
    "||adform.net^",
    "||yieldmo.com^",
    "||teads.tv^",
    "||spotxchange.com^",
    "||media.net^",
    "||advertising.com^",
    "||adroll.com^",
    "||quantserve.com^",
    "||pixel.quantserve.com^",
    "||scorecardresearch.com^",
    "||sb.scorecardresearch.com^",
    "||moatads.com^",
    "||z.moatads.com^",
    "||doubleverify.com^",
    "||adsafeprotected.com^",
    "||rlcdn.com^",
    "||pippio.com^",
    "||tapad.com^",
    "||bluekai.com^",
    "||exelator.com^",
    "||agkn.com^",
    "||eyeota.net^",
    "||liadm.com^",
    "||id5-sync.com^",
    "||3lift.com^",
    "||contextual.media.net^",
    // DMPs & Cross-Site Tracking
    "||demdex.net^",
    "||dpm.demdex.net^",
    "||krxd.net^",
    "||omtrdc.net^",
    "||2o7.net^",
    "||everesttech.net^",
    "||addthis.com^",
    "||sharethis.com^",
    // Analytics, Session Replay & Telemetry
    "||hotjar.com^",
    "||static.hotjar.com^",
    "||script.hotjar.com^",
    "||segment.io^",
    "||api.segment.io^",
    "||cdn.segment.com^",
    "||mixpanel.com^",
    "||api.mixpanel.com^",
    "||cdn.mxpnl.com^",
    "||amplitude.com^",
    "||api.amplitude.com^",
    "||cdn.amplitude.com^",
    "||fullstory.com^",
    "||rs.fullstory.com^",
    "||logrocket.io^",
    "||cdn.lr-ingest.io^",
    "||heapanalytics.com^",
    "||cdn.heapanalytics.com^",
    "||mouseflow.com^",
    "||crazyegg.com^",
    "||luckyorange.com^",
    "||inspectlet.com^",
    "||kissmetrics.com^",
    "||chartbeat.com^",
    "||static.chartbeat.com^",
    "||optimizely.com^",
    "||cdn.optimizely.com^",
    "||vwo.com^",
    "||dev.visualwebsiteoptimizer.com^",
    "||launchdarkly.com^",
    "||events.launchdarkly.com^",
    "||sentry.io^",
    "||browser.sentry-cdn.com^",
    "||bugsnag.com^",
    "||notify.bugsnag.com^",
    "||newrelic.com^",
    "||js-agent.newrelic.com^",
    "||bam.nr-data.net^",
    "||datadoghq-browser-agent.com^",
    "||browser-intake-datadoghq.com^",
    "||posthog.com^",
    "||app.posthog.com^",
    // Marketing & CRM Beacons
    "||hs-analytics.net^",
    "||hs-scripts.com^",
    "||hsadspixel.net^",
    "||js.hs-scripts.com^",
    "||pardot.com^",
    "||pi.pardot.com^",
    "||mktoresp.com^",
    "||munchkin.marketo.net^",
    "||intercom.io^",
    "||widget.intercom.io^",
    "||drift.com^",
    "||js.driftt.com^",
    "||klaviyo.com^",
    "||static.klaviyo.com^",
    // Yandex / Yahoo / Reddit / Pinterest Trackers
    "||mc.yandex.ru^",
    "||yandex.ru/metrika^",
    "||an.yandex.ru^",
    "||ads.yahoo.com^",
    "||udc.yahoo.com^",
    "||alb.reddit.com^",
    "||events.redditmedia.com^",
    "||ct.pinterest.com^",
    "||tr.snapchat.com^",
    "||sc-static.net^",
    // Common URL patterns & ad paths
    "/pagead.js$script",
    "/ads/ga-audiences$image,script",
    "||adserver.^",
    "||track.^$third-party",
    "||tracker.^$third-party",
    "||pixel.^$image,third-party",
    "||beacon.^$third-party",
    "||telemetry.^$third-party",
];

/// Result of checking a single request against [`AdblockShield`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockDecision {
    Allowed,
    Blocked { rule: String },
}

impl BlockDecision {
    pub fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }
}

/// Recent blocked item recorded for a tab's shield popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedEntry {
    pub url: String,
    pub rule: String,
    pub request_type: String,
}

/// Per-tab blocking summary.
#[derive(Debug, Clone, Default)]
pub struct TabBlockStats {
    pub blocked_count: u64,
    pub recent: VecDeque<BlockedEntry>,
}

/// Thread-safe (`Send + Sync`) pure Rust ad & tracker shield.
pub struct AdblockShield {
    engine: RwLock<Engine>,
    enabled: AtomicBool,
    total_blocked: AtomicU64,
    tab_stats: Mutex<HashMap<u64, TabBlockStats>>,
    allowlisted_hosts: RwLock<HashSet<String>>,
    loaded_rule_count: usize,
}

impl Default for AdblockShield {
    fn default() -> Self {
        Self::new()
    }
}

impl AdblockShield {
    /// Creates a shield preloaded with [`BUILTIN_RULES`].
    pub fn new() -> Self {
        Self::with_extra_filter_dir(None)
    }

    /// Creates a shield preloaded with [`BUILTIN_RULES`] plus any `.txt` EasyList files
    /// found in `dir` (for example `~/.config/zen-browser-lite/filters/`).
    pub fn with_extra_filter_dir(dir: Option<&Path>) -> Self {
        let mut filter_set = FilterSet::new(true);
        let mut list_text = BUILTIN_RULES.join("\n");
        let mut rule_count = BUILTIN_RULES.len();

        if let Some(dir_path) = dir
            && dir_path.is_dir()
            && let Ok(entries) = std::fs::read_dir(dir_path)
        {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("txt")
                    && let Ok(extra) = std::fs::read_to_string(&path)
                {
                    let non_empty = extra
                        .lines()
                        .filter(|l| {
                            let t = l.trim();
                            !t.is_empty() && !t.starts_with('!') && !t.starts_with('[')
                        })
                        .count();
                    rule_count += non_empty;
                    list_text.push('\n');
                    list_text.push_str(&extra);
                }
            }
        }

        filter_set.add_filter_list(list_text, ParseOptions::default());
        let engine = Engine::new_with_filter_set(filter_set);

        Self {
            engine: RwLock::new(engine),
            enabled: AtomicBool::new(true),
            total_blocked: AtomicU64::new(0),
            tab_stats: Mutex::new(HashMap::new()),
            allowlisted_hosts: RwLock::new(HashSet::new()),
            loaded_rule_count: rule_count,
        }
    }

    /// Evaluates whether `url` requested from `source_url` should be blocked.
    pub fn should_block(
        &self,
        tab_id: u64,
        url: &str,
        source_url: &str,
        request_type: &str,
    ) -> BlockDecision {
        if !self.is_enabled() {
            return BlockDecision::Allowed;
        }

        if let Some(host) = extract_normalized_host(source_url)
            && self.is_host_allowlisted(&host)
        {
            return BlockDecision::Allowed;
        }

        let Ok(req) = Request::new(url, source_url, request_type, "GET") else {
            return BlockDecision::Allowed;
        };

        let result = {
            let engine = self
                .engine
                .read()
                .expect("adblock engine lock should not be poisoned");
            engine.check_network_request(&req)
        };

        if result.should_block() {
            let rule = result
                .filter
                .as_ref()
                .map(|info| info.raw_line.clone().unwrap_or_else(|| format!("{info:?}")))
                .unwrap_or_else(|| "matched".to_string());

            self.total_blocked.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut map) = self.tab_stats.lock() {
                let stats = map.entry(tab_id).or_default();
                stats.blocked_count += 1;
                if stats.recent.len() >= MAX_RECENT_BLOCKED {
                    stats.recent.pop_front();
                }
                stats.recent.push_back(BlockedEntry {
                    url: url.to_string(),
                    rule: rule.clone(),
                    request_type: request_type.to_string(),
                });
            }

            BlockDecision::Blocked { rule }
        } else {
            BlockDecision::Allowed
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn toggle(&self) -> bool {
        let prev = self.enabled.fetch_xor(true, Ordering::Relaxed);
        !prev
    }

    pub fn allowlist_host(&self, host: &str) {
        if let Some(norm) = normalize_host(host)
            && let Ok(mut set) = self.allowlisted_hosts.write()
        {
            set.insert(norm);
        }
    }

    pub fn remove_allowlist_host(&self, host: &str) {
        if let Some(norm) = normalize_host(host)
            && let Ok(mut set) = self.allowlisted_hosts.write()
        {
            set.remove(&norm);
        }
    }

    pub fn is_host_allowlisted(&self, host: &str) -> bool {
        let Some(norm) = normalize_host(host) else {
            return false;
        };
        self.allowlisted_hosts
            .read()
            .map(|set| set.contains(&norm))
            .unwrap_or(false)
    }

    pub fn total_blocked(&self) -> u64 {
        self.total_blocked.load(Ordering::Relaxed)
    }

    pub fn tab_stats(&self, tab_id: u64) -> TabBlockStats {
        self.tab_stats
            .lock()
            .ok()
            .and_then(|map| map.get(&tab_id).cloned())
            .unwrap_or_default()
    }

    pub fn clear_tab(&self, tab_id: u64) {
        if let Ok(mut map) = self.tab_stats.lock() {
            map.remove(&tab_id);
        }
    }

    pub fn rule_count(&self) -> usize {
        self.loaded_rule_count
    }
}

/// Extracts a normalized lowercase hostname (stripping `www.`) from a URL string.
pub fn extract_normalized_host(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let host = parsed.host_str()?;
    normalize_host(host)
}

fn normalize_host(host: &str) -> Option<String> {
    let trimmed = host.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    let stripped = trimmed.strip_prefix("www.").unwrap_or(&trimmed);
    Some(stripped.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn shield_is_send_and_sync() {
        assert_send_sync::<AdblockShield>();
    }

    #[test]
    fn blocks_ads_and_trackers_allows_normal_assets() {
        let shield = AdblockShield::new();
        assert!(shield.rule_count() >= 100);

        let d1 = shield.should_block(
            1,
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://example.com/news",
            "script",
        );
        assert!(d1.is_blocked());

        let d2 = shield.should_block(
            1,
            "https://www.google-analytics.com/analytics.js",
            "https://example.com/news",
            "script",
        );
        assert!(d2.is_blocked());

        let d3 = shield.should_block(
            1,
            "https://en.wikipedia.org/static/images/project-logos/enwiki.png",
            "https://en.wikipedia.org/wiki/Rust",
            "image",
        );
        assert_eq!(d3, BlockDecision::Allowed);
        assert_eq!(shield.total_blocked(), 2);
        assert_eq!(shield.tab_stats(1).blocked_count, 2);
        assert_eq!(shield.tab_stats(1).recent.len(), 2);
    }

    #[test]
    fn allowlist_and_toggle_work() {
        let shield = AdblockShield::new();
        shield.allowlist_host("www.example.com");
        assert!(shield.is_host_allowlisted("example.com"));

        let d = shield.should_block(
            7,
            "https://doubleclick.net/pixel.gif",
            "https://example.com/page",
            "image",
        );
        assert_eq!(d, BlockDecision::Allowed);

        shield.remove_allowlist_host("example.com");
        let d = shield.should_block(
            7,
            "https://doubleclick.net/pixel.gif",
            "https://example.com/page",
            "image",
        );
        assert!(d.is_blocked());

        assert!(!shield.toggle());
        let d_off = shield.should_block(
            7,
            "https://doubleclick.net/pixel.gif",
            "https://example.com/page",
            "image",
        );
        assert_eq!(d_off, BlockDecision::Allowed);
        assert!(shield.toggle());
    }

    #[test]
    fn loads_extra_filter_lists_from_dir() {
        let tmp = std::env::temp_dir().join(format!("zen-adblock-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("custom.txt"),
            "! comment\n||custom-annoying-tracker.test^\n",
        )
        .unwrap();

        let shield = AdblockShield::with_extra_filter_dir(Some(&tmp));
        let decision = shield.should_block(
            2,
            "https://custom-annoying-tracker.test/beacon.js",
            "https://news.ycombinator.com/",
            "script",
        );
        assert!(decision.is_blocked());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
