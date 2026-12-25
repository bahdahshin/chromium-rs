// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Unit tests for the parts of this crate that do not need a `GURL` or a PAC
//! parser. See the crate documentation for the tests that are not ported.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::Value;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::{ProxyServer, Scheme};
use net_log_s1::net_log_event_type::NetLogEventType;

use crate::pac_file_data::PacFileData;
use crate::pac_retry_throttler::{OneShotTimer, PacRetryThrottler};
use crate::proxy_config::ProxyConfig;
use crate::proxy_info::ProxyInfo;
use crate::proxy_list::{ProxyList, ProxyListNetLog};
use crate::proxy_retry_info::{ProxyRetryInfo, ProxyRetryInfoMap};
use crate::resolve_host_request::ResolveHostResult;

/// A net log that records the events it gets.
#[derive(Default)]
struct RecordingNetLog {
    events: RefCell<Vec<(String, String)>>,
}

impl ProxyListNetLog for RecordingNetLog {
    fn add_event_with_string_params(&self, event_type: NetLogEventType, name: &str, value: &str) {
        assert_eq!(event_type, NetLogEventType::ProxyListFallback);
        self.events
            .borrow_mut()
            .push((name.to_string(), value.to_string()));
    }
}

/// A timer that only records whether it runs and for how long.
#[derive(Default)]
struct FakeTimer {
    running: Rc<RefCell<Option<TimeDelta>>>,
}

impl OneShotTimer for FakeTimer {
    fn is_running(&self) -> bool {
        self.running.borrow().is_some()
    }

    fn start(&mut self, delay: TimeDelta) {
        *self.running.borrow_mut() = Some(delay);
    }

    fn stop(&mut self) {
        *self.running.borrow_mut() = None;
    }
}

/// An HTTP proxy `host:port`.
fn http_proxy(host: &str, port: u16) -> ProxyChain {
    ProxyChain::from_server(ProxyServer::new(
        Scheme::Http,
        HostPortPair::new(host, port),
    ))
}

/// A list `PROXY foopy1:80; PROXY foopy2:80; PROXY foopy3:80`.
fn three_proxies() -> ProxyList {
    let mut list = ProxyList::new();
    list.add_proxy_chain(http_proxy("foopy1", 80));
    list.add_proxy_chain(http_proxy("foopy2", 80));
    list.add_proxy_chain(http_proxy("foopy3", 80));
    list
}

/// Retry info that is bad for one more day.
fn bad_for_a_day(now: TimeTicks) -> ProxyRetryInfo {
    ProxyRetryInfo {
        bad_until: now + TimeDelta::from_days(1),
        net_error: 0,
    }
}

fn debug(list: &ProxyList) -> String {
    list.to_debug_string().unwrap_or_default()
}

#[test]
fn deprioritize_bad_proxy_chains_empty_map() {
    // With an empty map there is no effect.
    let mut list = three_proxies();
    list.deprioritize_bad_proxy_chains(&ProxyRetryInfoMap::new(), TimeTicks::default(), false);
    assert_eq!(
        debug(&list),
        "PROXY foopy1:80;PROXY foopy2:80;PROXY foopy3:80"
    );
}

#[test]
fn deprioritize_bad_proxy_chains_some_bad() {
    // Two of the three chains are bad. They are retried last.
    let now = TimeTicks::from_origin(TimeDelta::from_secs(1000));
    let mut list = three_proxies();
    let mut map = ProxyRetryInfoMap::new();
    map.insert(http_proxy("foopy1", 80), bad_for_a_day(now));
    map.insert(http_proxy("foopy3", 80), bad_for_a_day(now));
    list.deprioritize_bad_proxy_chains(&map, now, false);
    assert_eq!(
        debug(&list),
        "PROXY foopy2:80;PROXY foopy1:80;PROXY foopy3:80"
    );
}

#[test]
fn deprioritize_bad_proxy_chains_all_bad() {
    // When every chain is bad, the order does not change.
    let now = TimeTicks::from_origin(TimeDelta::from_secs(1000));
    let mut list = three_proxies();
    let mut map = ProxyRetryInfoMap::new();
    map.insert(http_proxy("foopy1", 80), bad_for_a_day(now));
    map.insert(http_proxy("foopy2", 80), bad_for_a_day(now));
    map.insert(http_proxy("foopy3", 80), bad_for_a_day(now));
    list.deprioritize_bad_proxy_chains(&map, now, false);
    assert_eq!(
        debug(&list),
        "PROXY foopy1:80;PROXY foopy2:80;PROXY foopy3:80"
    );
}

#[test]
fn deprioritize_bad_proxy_chains_remove_bad() {
    // Two of the three chains are bad, and are removed.
    let now = TimeTicks::from_origin(TimeDelta::from_secs(1000));
    let mut list = three_proxies();
    let mut map = ProxyRetryInfoMap::new();
    map.insert(http_proxy("foopy1", 80), bad_for_a_day(now));
    map.insert(http_proxy("foopy3", 80), bad_for_a_day(now));
    list.deprioritize_bad_proxy_chains(&map, now, true);
    assert_eq!(debug(&list), "PROXY foopy2:80");
}

#[test]
fn deprioritize_ignores_chains_whose_retry_time_passed() {
    // A bad chain whose `bad_until` is before `now` is retried in its place.
    let now = TimeTicks::from_origin(TimeDelta::from_secs(1000));
    let mut list = three_proxies();
    let mut map = ProxyRetryInfoMap::new();
    map.insert(
        http_proxy("foopy1", 80),
        ProxyRetryInfo {
            bad_until: now - TimeDelta::from_secs(1),
            net_error: 0,
        },
    );
    list.deprioritize_bad_proxy_chains(&map, now, false);
    assert_eq!(
        debug(&list),
        "PROXY foopy1:80;PROXY foopy2:80;PROXY foopy3:80"
    );
}

#[test]
fn remove_proxies_without_scheme() {
    let mut list = ProxyList::new();
    list.add_proxy_chain(http_proxy("foopy", 10));
    list.add_proxy_chain(ProxyChain::from_server(ProxyServer::new(
        Scheme::Socks5,
        HostPortPair::new("foopy2", 1080),
    )));
    list.add_proxy_chain(ProxyChain::from_server(ProxyServer::new(
        Scheme::Socks4,
        HostPortPair::new("foopy11", 1080),
    )));
    list.add_proxy_chain(http_proxy("foopy3", 80));
    list.add_proxy_chain(ProxyChain::direct());

    // Remove anything that isn't HTTP.
    list.remove_proxies_without_scheme(Scheme::Http as i32);
    assert_eq!(debug(&list), "PROXY foopy:10;PROXY foopy3:80;DIRECT");

    // Remove anything that isn't SOCKS4. Only DIRECT is left.
    list.remove_proxies_without_scheme(Scheme::Socks4 as i32);
    assert_eq!(debug(&list), "DIRECT");
}

#[test]
fn fallback_puts_the_first_proxy_on_the_retry_list() {
    let now = TimeTicks::from_origin(TimeDelta::from_secs(1000));
    let log = RecordingNetLog::default();
    let mut list = three_proxies();
    let mut map = ProxyRetryInfoMap::new();

    assert!(list.fallback(&mut map, -104, now, &log));
    assert_eq!(debug(&list), "PROXY foopy2:80;PROXY foopy3:80");
    let info = map[&http_proxy("foopy1", 80)];
    assert_eq!(info.net_error, -104);
    assert_eq!(info.bad_until, now + TimeDelta::from_minutes(5));
    assert_eq!(
        log.events.borrow().as_slice(),
        [("bad_proxy_chain".to_string(), "[foopy1:80]".to_string())]
    );

    // The last proxy has nothing after it.
    assert!(list.fallback(&mut map, 0, now, &log));
    assert!(!list.fallback(&mut map, 0, now, &log));
    assert!(list.is_empty());
}

#[test]
fn fallback_keeps_the_later_retry_time() {
    // A later `bad_until` already in the map is kept.
    let now = TimeTicks::from_origin(TimeDelta::from_secs(1000));
    let log = RecordingNetLog::default();
    let mut list = three_proxies();
    let mut map = ProxyRetryInfoMap::new();
    let later = now + TimeDelta::from_days(1);
    map.insert(
        http_proxy("foopy1", 80),
        ProxyRetryInfo {
            bad_until: later,
            net_error: -7,
        },
    );
    list.fallback(&mut map, -104, now, &log);
    assert_eq!(map[&http_proxy("foopy1", 80)].bad_until, later);
    assert_eq!(map[&http_proxy("foopy1", 80)].net_error, -7);
}

#[test]
fn set_single_proxy_chain_drops_invalid_chains() {
    let mut list = ProxyList::new();
    list.add_proxy_chain(ProxyChain::new());
    assert!(list.is_empty());
    list.set_single_proxy_chain(ProxyChain::direct());
    assert_eq!(debug(&list), "DIRECT");
}

#[test]
fn pac_retry_throttler_backs_off_and_resets() {
    let now = TimeTicks::from_origin(TimeDelta::from_secs(1000));
    let mut throttler = PacRetryThrottler::new(FakeTimer::default());
    let fired = Rc::new(RefCell::new(0));

    let counter = fired.clone();
    throttler.on_runtime_failure(now, Box::new(move || *counter.borrow_mut() += 1));
    assert!(throttler.is_scheduled());
    assert!(throttler.has_failed_during_current_load());
    assert!(throttler.is_in_backoff_window(now + TimeDelta::from_secs(1)));
    assert!(!throttler.is_in_backoff_window(now + TimeDelta::from_secs(8)));

    // A second failure in the same load does nothing.
    throttler.on_runtime_failure(now, Box::new(|| panic!("not scheduled twice")));

    throttler.on_retry_schedule_timer_fired();
    assert_eq!(*fired.borrow(), 1);
    assert!(!throttler.has_failed_during_current_load());
    assert!(!throttler.is_in_backoff_window(now));

    // Later failures use the next steps: 32s, 2m, then 4h, which stays.
    throttler.on_runtime_failure(now, Box::new(|| {}));
    assert!(throttler.is_in_backoff_window(now + TimeDelta::from_secs(31)));
    assert!(!throttler.is_in_backoff_window(now + TimeDelta::from_secs(32)));
    throttler.on_retry_schedule_timer_fired();
    throttler.on_runtime_failure(now, Box::new(|| {}));
    assert!(throttler.is_in_backoff_window(now + TimeDelta::from_minutes(1)));
    throttler.on_retry_schedule_timer_fired();
    throttler.on_runtime_failure(now, Box::new(|| {}));
    assert!(throttler.is_in_backoff_window(now + TimeDelta::from_hours(1)));
    assert!(!throttler.is_in_backoff_window(now + TimeDelta::from_hours(4)));

    // Resetting cancels the retry and clears the steps.
    throttler.reset_retry_state();
    assert!(!throttler.is_scheduled());
    assert!(!throttler.has_failed_during_current_load());
    throttler.on_runtime_failure(now, Box::new(|| {}));
    assert!(throttler.is_in_backoff_window(now + TimeDelta::from_secs(7)));
    assert!(!throttler.is_in_backoff_window(now + TimeDelta::from_secs(8)));
}

#[test]
fn pac_file_data_kinds_and_equality() {
    let text = PacFileData::from_utf8("function FindProxyForURL() {}");
    assert_eq!(text.utf16().map(|u| u.len()), Some(29));
    assert!(text.url().is_none());
    assert!(text.equals(&PacFileData::from_utf16(text.utf16().unwrap_or_default())));
    assert!(!text.equals(&PacFileData::for_auto_detect()));
    assert!(PacFileData::for_auto_detect().equals(&PacFileData::for_auto_detect()));
    assert!(PacFileData::for_auto_detect().utf16().is_none());
}

#[test]
fn resolve_host_result_adds_its_fields() {
    let mut dict = BTreeMap::new();
    ResolveHostResult::new(-105, true).add_to_dict(&mut dict);
    assert_eq!(dict.get("net_error"), Some(&Value::Int(-105)));
    assert_eq!(dict.get("is_address_list_empty"), Some(&Value::Bool(true)));
}

#[test]
fn proxy_config_direct_and_automatic_settings() {
    let direct = ProxyConfig::create_direct();
    assert_eq!(direct.to_value(), Value::Dict(BTreeMap::new()));
    assert!(!direct.has_automatic_settings());
    assert!(direct.equals(&ProxyConfig::new()));

    let mut auto = ProxyConfig::create_auto_detect();
    assert!(auto.has_automatic_settings());
    assert!(!direct.equals(&auto));
    auto.clear_automatic_settings();
    assert!(!auto.has_automatic_settings());
    assert!(auto.equals(&direct));
}

#[test]
fn proxy_config_for_testing_has_a_proxy_list() {
    let config = ProxyConfig::create_for_testing(three_proxies());
    assert!(!config.proxy_rules().empty());
    assert!(config.equals(&ProxyConfig::create_for_testing(three_proxies())));
}

#[test]
fn proxy_info_uses_direct_and_fallback() {
    let mut info = ProxyInfo::direct();
    assert!(info.is_direct());
    assert!(info.is_direct_only());
    assert!(!info.did_bypass_proxy());

    info.use_direct_with_bypassed_proxy();
    assert!(info.did_bypass_proxy());

    info.use_proxy_chain(http_proxy("foopy1", 80));
    assert!(!info.did_bypass_proxy());
    assert!(!info.is_direct());
    assert!(!info.contains_multi_proxy_chain());
    assert_eq!(info.to_pac_string().as_deref(), Some("PROXY foopy1:80"));

    let log = RecordingNetLog::default();
    let now = TimeTicks::from_origin(TimeDelta::from_secs(1000));
    assert!(!info.fallback(-104, now, &log));
    assert!(info.is_empty());
    assert!(info.proxy_chain().is_none());
}
