// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use url_parse_s1::gurl;
use url_s3::origin::Origin;

use super::*;

fn origin_of_url(spec: &str) -> Origin {
    origin_of(&gurl(spec))
}

/// An in-memory user store, as the test store of `components-prefs-s2`.
#[derive(Default)]
struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A service with the agent prefs registered, and an in-memory user store.
fn make_prefs() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    register_profile_prefs_on(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

#[test]
fn registers_expected_defaults() {
    let service = make_prefs();
    let prefs = Some(service.as_ref());
    assert!(!service.get_boolean(AGENTS_AUTO_APPROVE_PERMISSIONS));
    assert_eq!(
        DEFAULT_ENTRY_POINT_POSITION,
        get_entry_point_position(prefs)
    );
    assert_eq!(DEFAULT_LEFT_CLICK_ACTION, get_left_click_action(prefs));
    assert_eq!(DEFAULT_HOVER_BEHAVIOR, get_hover_behavior(prefs));
    assert_eq!(
        TimeDelta::from_millis(i64::from(DEFAULT_HOVER_DELAY_MS)),
        get_hover_delay(prefs)
    );
    assert_eq!(DEFAULT_FLYOUT_CONTENT, get_flyout_content(prefs));
    assert_eq!(
        get_default_side_panel_right_aligned(),
        is_side_panel_right_aligned(prefs)
    );
    assert_eq!(DEFAULT_TAB_INDICATOR_STYLE, get_tab_indicator_style(prefs));
    assert_eq!(
        DEFAULT_SHOW_NOTIFICATION_CENTER_BUTTON,
        should_show_notification_center_button(prefs)
    );
    assert_eq!(
        DEFAULT_SHOW_ACTUATION_OVERLAY,
        should_show_actuation_overlay(prefs)
    );
    assert!(get_always_allowed_origins(prefs).is_empty());
    assert!(get_always_disallowed_origins(prefs).is_empty());
    assert!(service.get_list(AGENTS_UNPINNED_EXTENSION_IDS).is_empty());
}

#[test]
fn null_prefs_returns_defaults() {
    assert_eq!(DEFAULT_ENTRY_POINT_POSITION, get_entry_point_position(None));
    assert_eq!(DEFAULT_LEFT_CLICK_ACTION, get_left_click_action(None));
    assert_eq!(DEFAULT_HOVER_BEHAVIOR, get_hover_behavior(None));
    assert_eq!(
        TimeDelta::from_millis(i64::from(DEFAULT_HOVER_DELAY_MS)),
        get_hover_delay(None)
    );
    assert_eq!(DEFAULT_FLYOUT_CONTENT, get_flyout_content(None));
    assert_eq!(
        get_default_side_panel_right_aligned(),
        is_side_panel_right_aligned(None)
    );
    assert_eq!(DEFAULT_TAB_INDICATOR_STYLE, get_tab_indicator_style(None));
    assert_eq!(
        DEFAULT_SHOW_NOTIFICATION_CENTER_BUTTON,
        should_show_notification_center_button(None)
    );
    assert_eq!(
        DEFAULT_SHOW_ACTUATION_OVERLAY,
        should_show_actuation_overlay(None)
    );
    assert!(get_always_allowed_origins(None).is_empty());
    assert!(get_always_disallowed_origins(None).is_empty());
    let example = origin_of_url("https://example.com");
    assert!(!is_origin_always_allowed(None, &example));
    assert!(!is_origin_always_disallowed(None, &example));
    assert!(!add_always_allowed_origin(None, &example));
    assert!(!add_always_disallowed_origin(None, &example));
    assert!(is_agent_pinned(None, "agent-a"));
    set_agent_pinned(None, "agent-a", false);
    toggle_agent_pinned(None, "agent-a");
}

#[test]
fn enum_getters_validate_range_and_fall_back_to_defaults() {
    let service = make_prefs();
    let prefs = Some(service.as_ref());

    service.set_integer(
        AGENTS_ENTRY_POINT_POSITION,
        EntryPointPosition::LeftOfOmnibox as i32,
    );
    assert_eq!(
        EntryPointPosition::LeftOfOmnibox,
        get_entry_point_position(prefs)
    );
    service.set_integer(AGENTS_ENTRY_POINT_POSITION, -1);
    assert_eq!(
        DEFAULT_ENTRY_POINT_POSITION,
        get_entry_point_position(prefs)
    );
    service.set_integer(
        AGENTS_ENTRY_POINT_POSITION,
        EntryPointPosition::MAX_VALUE + 1,
    );
    assert_eq!(
        DEFAULT_ENTRY_POINT_POSITION,
        get_entry_point_position(prefs)
    );

    service.set_integer(
        AGENTS_LEFT_CLICK_ACTION,
        LeftClickAction::ChatAboutCurrentTab as i32,
    );
    assert_eq!(
        LeftClickAction::ChatAboutCurrentTab,
        get_left_click_action(prefs)
    );
    service.set_integer(AGENTS_LEFT_CLICK_ACTION, -5);
    assert_eq!(DEFAULT_LEFT_CLICK_ACTION, get_left_click_action(prefs));
    service.set_integer(AGENTS_LEFT_CLICK_ACTION, LeftClickAction::MAX_VALUE + 1);
    assert_eq!(DEFAULT_LEFT_CLICK_ACTION, get_left_click_action(prefs));

    service.set_integer(
        AGENTS_HOVER_BEHAVIOR,
        HoverBehavior::OpenFlyoutPermanent as i32,
    );
    assert_eq!(
        HoverBehavior::OpenFlyoutPermanent,
        get_hover_behavior(prefs)
    );
    service.set_integer(AGENTS_HOVER_BEHAVIOR, -1);
    assert_eq!(DEFAULT_HOVER_BEHAVIOR, get_hover_behavior(prefs));
    service.set_integer(AGENTS_HOVER_BEHAVIOR, HoverBehavior::MAX_VALUE + 1);
    assert_eq!(DEFAULT_HOVER_BEHAVIOR, get_hover_behavior(prefs));

    service.set_integer(
        AGENTS_TAB_INDICATOR_STYLE,
        TabIndicatorStyle::LeftOfFavicon as i32,
    );
    assert_eq!(
        TabIndicatorStyle::LeftOfFavicon,
        get_tab_indicator_style(prefs)
    );
    service.set_integer(
        AGENTS_TAB_INDICATOR_STYLE,
        TabIndicatorStyle::AroundFavicon as i32,
    );
    assert_eq!(
        TabIndicatorStyle::AroundFavicon,
        get_tab_indicator_style(prefs)
    );
    service.set_integer(
        AGENTS_TAB_INDICATOR_STYLE,
        TabIndicatorStyle::AroundTab as i32,
    );
    assert_eq!(TabIndicatorStyle::AroundTab, get_tab_indicator_style(prefs));
    service.set_integer(AGENTS_TAB_INDICATOR_STYLE, -1);
    assert_eq!(DEFAULT_TAB_INDICATOR_STYLE, get_tab_indicator_style(prefs));
    service.set_integer(AGENTS_TAB_INDICATOR_STYLE, TabIndicatorStyle::MAX_VALUE + 1);
    assert_eq!(DEFAULT_TAB_INDICATOR_STYLE, get_tab_indicator_style(prefs));
}

#[test]
fn flyout_content_honors_pref() {
    let service = make_prefs();
    service.set_integer(AGENTS_FLYOUT_CONTENT, FlyoutContent::Agent as i32);
    assert_eq!(
        FlyoutContent::Agent,
        get_flyout_content(Some(service.as_ref()))
    );
}

#[test]
fn flyout_content_falls_back_to_default_when_negative() {
    let service = make_prefs();
    service.set_integer(AGENTS_FLYOUT_CONTENT, -1);
    assert_eq!(
        DEFAULT_FLYOUT_CONTENT,
        get_flyout_content(Some(service.as_ref()))
    );
}

#[test]
fn flyout_content_falls_back_to_default_when_above_max() {
    let service = make_prefs();
    service.set_integer(AGENTS_FLYOUT_CONTENT, FlyoutContent::MAX_VALUE + 1);
    assert_eq!(
        DEFAULT_FLYOUT_CONTENT,
        get_flyout_content(Some(service.as_ref()))
    );
}

#[test]
fn hover_delay_clamps_to_valid_range() {
    let service = make_prefs();
    let prefs = Some(service.as_ref());
    service.set_integer(AGENTS_HOVER_DELAY_MS, -100);
    assert_eq!(TimeDelta::from_millis(0), get_hover_delay(prefs));
    service.set_integer(AGENTS_HOVER_DELAY_MS, 0);
    assert_eq!(TimeDelta::from_millis(0), get_hover_delay(prefs));
    service.set_integer(AGENTS_HOVER_DELAY_MS, 450);
    assert_eq!(TimeDelta::from_millis(450), get_hover_delay(prefs));
    service.set_integer(AGENTS_HOVER_DELAY_MS, MAX_HOVER_DELAY_MS);
    assert_eq!(
        TimeDelta::from_millis(i64::from(MAX_HOVER_DELAY_MS)),
        get_hover_delay(prefs)
    );
    service.set_integer(AGENTS_HOVER_DELAY_MS, MAX_HOVER_DELAY_MS + 500);
    assert_eq!(
        TimeDelta::from_millis(i64::from(MAX_HOVER_DELAY_MS)),
        get_hover_delay(prefs)
    );
}

#[test]
fn side_panel_right_aligned_honors_pref_and_clear() {
    let service = make_prefs();
    let prefs = Some(service.as_ref());
    assert_eq!(is_rtl(), is_side_panel_right_aligned(prefs));
    service.set_boolean(AGENTS_SIDE_PANEL_RIGHT_ALIGNED, true);
    assert!(is_side_panel_right_aligned(prefs));
    service.set_boolean(AGENTS_SIDE_PANEL_RIGHT_ALIGNED, false);
    assert!(!is_side_panel_right_aligned(prefs));
    service.clear_pref(AGENTS_SIDE_PANEL_RIGHT_ALIGNED);
    assert_eq!(is_rtl(), is_side_panel_right_aligned(prefs));
}

#[test]
fn side_panel_default_follows_the_locale() {
    set_is_rtl_for_testing(true);
    let service = make_prefs();
    assert!(is_side_panel_right_aligned(Some(service.as_ref())));
    set_is_rtl_for_testing(false);
    assert!(!is_side_panel_right_aligned(Some(service.as_ref())));
}

#[test]
fn show_notification_center_button_defaults_to_false() {
    let service = make_prefs();
    assert!(!should_show_notification_center_button(Some(
        service.as_ref()
    )));
}

#[test]
fn show_notification_center_button_honors_false() {
    let service = make_prefs();
    service.set_boolean(AGENTS_SHOW_NOTIFICATION_CENTER_BUTTON, true);
    service.set_boolean(AGENTS_SHOW_NOTIFICATION_CENTER_BUTTON, false);
    assert!(!should_show_notification_center_button(Some(
        service.as_ref()
    )));
}

#[test]
fn show_notification_center_button_honors_true() {
    let service = make_prefs();
    service.set_boolean(AGENTS_SHOW_NOTIFICATION_CENTER_BUTTON, false);
    service.set_boolean(AGENTS_SHOW_NOTIFICATION_CENTER_BUTTON, true);
    assert!(should_show_notification_center_button(Some(
        service.as_ref()
    )));
}

#[test]
fn show_actuation_overlay_honors_pref() {
    let service = make_prefs();
    let prefs = Some(service.as_ref());
    service.set_boolean(AGENTS_SHOW_ACTUATION_OVERLAY, false);
    assert!(!should_show_actuation_overlay(prefs));
    service.set_boolean(AGENTS_SHOW_ACTUATION_OVERLAY, true);
    assert!(should_show_actuation_overlay(prefs));
}

#[test]
fn parse_origin_setting_normalizes_and_validates() {
    assert_eq!(
        Some(origin_of_url("https://example.com")),
        parse_origin_setting("https://example.com")
    );
    assert_eq!(
        Some(origin_of_url("https://example.com")),
        parse_origin_setting("  https://example.com:443/path?a=1#frag  ")
    );
    assert_eq!(
        Some(origin_of_url("http://localhost:8080")),
        parse_origin_setting("http://localhost:8080/dashboard")
    );
    assert_eq!(
        Some(origin_of_url("https://example.com")),
        parse_origin_setting("example.com")
    );
    assert_eq!(
        Some(origin_of_url("https://localhost:8080")),
        parse_origin_setting("localhost:8080")
    );
    assert_eq!(
        Some(origin_of_url("https://127.0.0.1:3000")),
        parse_origin_setting("127.0.0.1:3000")
    );
    assert_eq!(
        Some(origin_of_url("https://[::1]:8080")),
        parse_origin_setting("[::1]:8080")
    );

    for rejected in [
        "",
        "   ",
        "not-a-site",
        "example.com bad",
        "chrome://settings",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "about:blank",
        "https://user:pass@example.com",
        "https://",
        "example..com",
        "12345",
        "https://12345",
        "127.1",
        "0x7f000001",
        "https://example.com:0",
        "http://example.com:0",
        "example.com:0",
        "*.example.com",
        "https://*.example.com",
        "a.com,b.com",
        "https://a.com,b.com",
    ] {
        assert_eq!(None, parse_origin_setting(rejected), "input {rejected:?}");
    }
}

#[test]
fn origin_lists_enforce_mutual_exclusion_and_disallow_precedence() {
    let service = make_prefs();
    let prefs = Some(service.as_ref());
    let alpha = origin_of_url("https://alpha.example");
    let beta = origin_of_url("https://beta.example");
    let chrome_origin = origin_of_url("chrome://settings");
    let port_zero_origin = origin_of_url("https://example.com:0");

    assert!(!add_always_allowed_origin(prefs, &chrome_origin));
    assert!(!add_always_allowed_origin(prefs, &port_zero_origin));
    assert!(!add_always_allowed_origin(prefs, &Origin::default()));
    assert!(!add_always_disallowed_origin(prefs, &chrome_origin));
    assert!(!add_always_disallowed_origin(prefs, &port_zero_origin));
    assert!(!add_always_disallowed_origin(prefs, &Origin::default()));

    assert!(add_always_allowed_origin(prefs, &alpha));
    assert!(add_always_allowed_origin(prefs, &alpha));
    assert!(add_always_allowed_origin(prefs, &beta));
    assert_eq!(
        vec![alpha.clone(), beta.clone()],
        get_always_allowed_origins(prefs)
    );
    assert!(is_origin_always_allowed(prefs, &alpha));
    assert!(!is_origin_always_disallowed(prefs, &alpha));

    // Moving `alpha` to disallowed removes it from allowed.
    assert!(add_always_disallowed_origin(prefs, &alpha));
    assert_eq!(vec![beta.clone()], get_always_allowed_origins(prefs));
    assert_eq!(vec![alpha.clone()], get_always_disallowed_origins(prefs));
    assert!(!is_origin_always_allowed(prefs, &alpha));
    assert!(is_origin_always_disallowed(prefs, &alpha));

    // Moving `alpha` back to allowed removes it from disallowed.
    assert!(add_always_allowed_origin(prefs, &alpha));
    assert_eq!(
        vec![beta.clone(), alpha.clone()],
        get_always_allowed_origins(prefs)
    );
    assert!(get_always_disallowed_origins(prefs).is_empty());

    // Removing entries updates prefs.
    remove_always_allowed_origin(prefs, &alpha);
    assert_eq!(vec![beta.clone()], get_always_allowed_origins(prefs));
    remove_always_disallowed_origin(prefs, &beta);

    // If the raw prefs hold the same origin in both lists, disallow wins.
    let allowed_list: List = vec![
        Value::String("https://alpha.example".to_owned()),
        Value::String("not-valid".to_owned()),
        Value::String("https://alpha.example".to_owned()),
        Value::String("https://beta.example".to_owned()),
    ];
    service.set_list(AGENTS_ALWAYS_ALLOWED_ORIGINS, allowed_list);
    let disallowed_list: List = vec![Value::String("https://alpha.example".to_owned())];
    service.set_list(AGENTS_ALWAYS_DISALLOWED_ORIGINS, disallowed_list);

    assert_eq!(vec![beta.clone()], get_always_allowed_origins(prefs));
    assert_eq!(vec![alpha.clone()], get_always_disallowed_origins(prefs));
    assert!(!is_origin_always_allowed(prefs, &alpha));
    assert!(is_origin_always_disallowed(prefs, &alpha));
    assert!(is_origin_always_allowed(prefs, &beta));
}

#[test]
fn per_agent_pinning_defaults_and_updates() {
    let service = make_prefs();
    let prefs = Some(service.as_ref());
    assert!(is_agent_pinned(prefs, "agent-a"));
    assert!(is_agent_pinned(prefs, "agent-b"));
    assert!(is_agent_pinned(prefs, ""));

    // An empty extension ID does nothing.
    set_agent_pinned(prefs, "", false);
    assert!(service.get_list(AGENTS_UNPINNED_EXTENSION_IDS).is_empty());

    // Unpinning is idempotent and does not add duplicate IDs.
    set_agent_pinned(prefs, "agent-a", false);
    set_agent_pinned(prefs, "agent-a", false);
    assert!(!is_agent_pinned(prefs, "agent-a"));
    assert!(is_agent_pinned(prefs, "agent-b"));
    assert_eq!(1, service.get_list(AGENTS_UNPINNED_EXTENSION_IDS).len());

    // Re-pinning removes the ID from the unpinned list.
    set_agent_pinned(prefs, "agent-a", true);
    assert!(is_agent_pinned(prefs, "agent-a"));
    assert!(service.get_list(AGENTS_UNPINNED_EXTENSION_IDS).is_empty());

    // Toggling flips the pin state back and forth.
    toggle_agent_pinned(prefs, "agent-b");
    assert!(!is_agent_pinned(prefs, "agent-b"));
    toggle_agent_pinned(prefs, "agent-b");
    assert!(is_agent_pinned(prefs, "agent-b"));
}
