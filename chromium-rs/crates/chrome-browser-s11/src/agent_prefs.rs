// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/agents/agent_prefs.h` and `agent_prefs.cc`.
//!
//! The C++ reads `base::i18n::IsRTL()` for the default side of the side panel.
//! The locale is not in the crates, so it is the thread-local flag of
//! [`set_is_rtl_for_testing`], which is false (left to right) by default.

use std::cell::Cell;
use std::collections::BTreeSet;

use chromium_base::time::TimeDelta;
use chromium_base::value::{List, Value};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_registry_syncable::PrefRegistrySyncable;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;
use net_base_s1::url_util::is_canonicalized_host_compliant;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `agents::prefs::EntryPointPosition`. Persisted as an integer in
/// `kAgentsEntryPointPosition`. Do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryPointPosition {
    LeftOfOmnibox = 0,
    RightOfOmnibox = 1,
    TabStrip = 2,
}

impl EntryPointPosition {
    /// `EntryPointPosition::kMaxValue`.
    pub const MAX_VALUE: i32 = Self::TabStrip as i32;

    fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::LeftOfOmnibox),
            1 => Some(Self::RightOfOmnibox),
            2 => Some(Self::TabStrip),
            _ => None,
        }
    }
}

/// `agents::prefs::LeftClickAction`. Persisted as an integer in
/// `kAgentsLeftClickAction`. Do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftClickAction {
    OpenFlyout = 0,
    NewFullScreenChat = 1,
    ChatAboutCurrentTab = 2,
}

impl LeftClickAction {
    /// `LeftClickAction::kMaxValue`.
    pub const MAX_VALUE: i32 = Self::ChatAboutCurrentTab as i32;

    fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::OpenFlyout),
            1 => Some(Self::NewFullScreenChat),
            2 => Some(Self::ChatAboutCurrentTab),
            _ => None,
        }
    }
}

/// `agents::prefs::HoverBehavior`. Persisted as an integer in
/// `kAgentsHoverBehavior`. Do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverBehavior {
    Off = 0,
    OpenFlyoutNotPersistent = 1,
    OpenFlyoutPermanent = 2,
}

impl HoverBehavior {
    /// `HoverBehavior::kMaxValue`.
    pub const MAX_VALUE: i32 = Self::OpenFlyoutPermanent as i32;

    fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Off),
            1 => Some(Self::OpenFlyoutNotPersistent),
            2 => Some(Self::OpenFlyoutPermanent),
            _ => None,
        }
    }
}

/// `agents::prefs::TabIndicatorStyle`. Persisted as an integer in
/// `kAgentsTabIndicatorStyle`. Do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabIndicatorStyle {
    RightOfTab = 0,
    LeftOfFavicon = 1,
    AroundFavicon = 2,
    AroundTab = 3,
}

impl TabIndicatorStyle {
    /// `TabIndicatorStyle::kMaxValue`.
    pub const MAX_VALUE: i32 = Self::AroundTab as i32;

    fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::RightOfTab),
            1 => Some(Self::LeftOfFavicon),
            2 => Some(Self::AroundFavicon),
            3 => Some(Self::AroundTab),
            _ => None,
        }
    }
}

/// `agents::prefs::FlyoutContent`. Persisted as an integer in
/// `kAgentsFlyoutContent`. Do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlyoutContent {
    /// The Chrome-provided agents flyout.
    Chrome = 0,
    /// The agent extension's action popup.
    Agent = 1,
}

impl FlyoutContent {
    /// `FlyoutContent::kMaxValue`.
    pub const MAX_VALUE: i32 = Self::Agent as i32;

    fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Chrome),
            1 => Some(Self::Agent),
            _ => None,
        }
    }
}

/// Boolean preference controlling whether agent permission requests are
/// auto-approved without prompting the user.
pub const AGENTS_AUTO_APPROVE_PERMISSIONS: &str = "agents.auto_approve_permissions";

/// Integer preference storing `EntryPointPosition`.
pub const AGENTS_ENTRY_POINT_POSITION: &str = "agents.entry_point_position";

/// Integer preference storing `LeftClickAction`.
pub const AGENTS_LEFT_CLICK_ACTION: &str = "agents.left_click_action";

/// Integer preference storing `HoverBehavior`.
pub const AGENTS_HOVER_BEHAVIOR: &str = "agents.hover_behavior";

/// Integer preference storing the hover delay in milliseconds, in
/// `[0, MAX_HOVER_DELAY_MS]`.
pub const AGENTS_HOVER_DELAY_MS: &str = "agents.hover_delay_ms";

/// Integer preference storing `FlyoutContent`.
pub const AGENTS_FLYOUT_CONTENT: &str = "agents.flyout_content";

/// Boolean preference controlling whether agent extension side panels align to
/// the physical right edge (true) or the physical left edge (false). When
/// unset, it defaults to the leading edge.
pub const AGENTS_SIDE_PANEL_RIGHT_ALIGNED: &str = "agents.side_panel_right_aligned";

/// Integer preference storing `TabIndicatorStyle`.
pub const AGENTS_TAB_INDICATOR_STYLE: &str = "agents.tab_indicator_style";

/// Boolean preference controlling whether the agent notification center button
/// is shown.
pub const AGENTS_SHOW_NOTIFICATION_CENTER_BUTTON: &str = "agents.show_notification_center_button";

/// Boolean preference controlling whether the content-area actuation overlay is
/// shown on tabs an agent is actively working on.
pub const AGENTS_SHOW_ACTUATION_OVERLAY: &str = "agents.show_actuation_overlay";

/// List preference storing the canonical HTTP(S) origins that agents are
/// always allowed to navigate to.
pub const AGENTS_ALWAYS_ALLOWED_ORIGINS: &str = "agents.always_allowed_origins";

/// List preference storing the canonical HTTP(S) origins that agents are
/// disallowed from navigating to. It takes precedence over
/// [`AGENTS_ALWAYS_ALLOWED_ORIGINS`].
pub const AGENTS_ALWAYS_DISALLOWED_ORIGINS: &str = "agents.always_disallowed_origins";

/// List preference storing the extension IDs of 3P agents that the user
/// unpinned. Agents not in this list are pinned by default.
pub const AGENTS_UNPINNED_EXTENSION_IDS: &str = "agents.unpinned_extension_ids";

/// `kDefaultEntryPointPosition`.
pub const DEFAULT_ENTRY_POINT_POSITION: EntryPointPosition = EntryPointPosition::RightOfOmnibox;
/// `kDefaultLeftClickAction`.
pub const DEFAULT_LEFT_CLICK_ACTION: LeftClickAction = LeftClickAction::OpenFlyout;
/// `kDefaultHoverBehavior`.
pub const DEFAULT_HOVER_BEHAVIOR: HoverBehavior = HoverBehavior::Off;
/// `kDefaultHoverDelayMs`.
pub const DEFAULT_HOVER_DELAY_MS: i32 = 300;
/// `kMaxHoverDelayMs`.
pub const MAX_HOVER_DELAY_MS: i32 = 1000;
/// `kDefaultTabIndicatorStyle`.
pub const DEFAULT_TAB_INDICATOR_STYLE: TabIndicatorStyle = TabIndicatorStyle::RightOfTab;
/// `kDefaultFlyoutContent`.
pub const DEFAULT_FLYOUT_CONTENT: FlyoutContent = FlyoutContent::Chrome;
/// `kDefaultShowNotificationCenterButton`.
pub const DEFAULT_SHOW_NOTIFICATION_CENTER_BUTTON: bool = false;
/// `kDefaultShowActuationOverlay`.
pub const DEFAULT_SHOW_ACTUATION_OVERLAY: bool = true;

thread_local! {
    static IS_RTL: Cell<bool> = const { Cell::new(false) };
}

/// Sets the value that stands for `base::i18n::IsRTL()` on this thread.
pub fn set_is_rtl_for_testing(is_rtl: bool) {
    IS_RTL.with(|flag| flag.set(is_rtl));
}

/// `base::i18n::IsRTL()`, from the flag of [`set_is_rtl_for_testing`].
fn is_rtl() -> bool {
    IS_RTL.with(Cell::get)
}

/// `agents::prefs::IsValidHttpOrHttpsOrigin`: whether `origin` is a
/// non-opaque HTTP(S) origin with a non-zero port.
pub fn is_valid_http_or_https_origin(origin: &Origin) -> bool {
    !origin.opaque()
        && origin.port() != 0
        && (origin.scheme() == b"http" || origin.scheme() == b"https")
}

fn is_valid_port_string(port: &str) -> bool {
    !port.is_empty() && port.len() <= 5 && port.bytes().all(|byte| byte.is_ascii_digit())
}

fn url_deps() -> Url<'static> {
    Url::default()
}

fn origin_of(url: &GURL) -> Origin {
    Origin::create(&url_deps(), url)
}

/// Each list entry that parses as an origin, without duplicates, in order.
fn read_origin_list_pref(prefs: Option<&PrefService>, pref_name: &str) -> Vec<Origin> {
    let Some(prefs) = prefs else {
        return Vec::new();
    };
    // Origins are keyed by their serialization, since the origin type has
    // interior mutability and is not a valid set key.
    let mut seen = BTreeSet::new();
    let mut origins = Vec::new();
    for value in prefs.get_list(pref_name) {
        let Some(text) = value.as_str() else {
            continue;
        };
        let Some(parsed) = parse_origin_setting(text) else {
            continue;
        };
        if !seen.insert(parsed.serialize()) {
            continue;
        }
        origins.push(parsed);
    }
    origins
}

/// Whether `value` is a string that parses to `origin`.
fn list_value_is_origin(value: &Value, origin: &Origin) -> bool {
    value
        .as_str()
        .and_then(parse_origin_setting)
        .is_some_and(|parsed| parsed == *origin)
}

fn remove_origin_from_list_pref(prefs: &PrefService, pref_name: &str, origin: &Origin) {
    if !is_valid_http_or_https_origin(origin) {
        return;
    }
    let found = prefs
        .get_list(pref_name)
        .iter()
        .any(|value| list_value_is_origin(value, origin));
    if !found {
        return;
    }
    ScopedListPrefUpdate::new(prefs, pref_name).get(|list| {
        list.retain(|value| !list_value_is_origin(value, origin));
    });
}

fn add_origin_to_list_pref(prefs: &PrefService, pref_name: &str, origin: &Origin) {
    // An HTTP(S) origin serializes as ASCII, since its host is canonical.
    let Ok(serialized) = String::from_utf8(origin.serialize()) else {
        return;
    };
    let present = prefs
        .get_list(pref_name)
        .iter()
        .any(|value| list_value_is_origin(value, origin));
    if present {
        return;
    }
    ScopedListPrefUpdate::new(prefs, pref_name).get(|list| {
        list.push(Value::String(serialized));
    });
}

/// `agents::prefs::RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySyncable) {
    register_profile_prefs_on(registry.registry());
}

/// The registrations of [`register_profile_prefs`], on a plain registry. The
/// syncable registry holds one.
fn register_profile_prefs_on(registry: &PrefRegistry) {
    let register = |path: &str, value: Value| {
        registry.register_preference(
            path,
            value,
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    };
    register(AGENTS_AUTO_APPROVE_PERMISSIONS, Value::Bool(false));
    register(
        AGENTS_ENTRY_POINT_POSITION,
        Value::Int(DEFAULT_ENTRY_POINT_POSITION as i32),
    );
    register(
        AGENTS_LEFT_CLICK_ACTION,
        Value::Int(DEFAULT_LEFT_CLICK_ACTION as i32),
    );
    register(
        AGENTS_HOVER_BEHAVIOR,
        Value::Int(DEFAULT_HOVER_BEHAVIOR as i32),
    );
    register(AGENTS_HOVER_DELAY_MS, Value::Int(DEFAULT_HOVER_DELAY_MS));
    register(
        AGENTS_FLYOUT_CONTENT,
        Value::Int(DEFAULT_FLYOUT_CONTENT as i32),
    );
    register(
        AGENTS_SIDE_PANEL_RIGHT_ALIGNED,
        Value::Bool(get_default_side_panel_right_aligned()),
    );
    register(
        AGENTS_TAB_INDICATOR_STYLE,
        Value::Int(DEFAULT_TAB_INDICATOR_STYLE as i32),
    );
    register(
        AGENTS_SHOW_NOTIFICATION_CENTER_BUTTON,
        Value::Bool(DEFAULT_SHOW_NOTIFICATION_CENTER_BUTTON),
    );
    register(
        AGENTS_SHOW_ACTUATION_OVERLAY,
        Value::Bool(DEFAULT_SHOW_ACTUATION_OVERLAY),
    );
    register(AGENTS_ALWAYS_ALLOWED_ORIGINS, Value::List(List::new()));
    register(AGENTS_ALWAYS_DISALLOWED_ORIGINS, Value::List(List::new()));
    register(AGENTS_UNPINNED_EXTENSION_IDS, Value::List(List::new()));
}

/// Reads an integer enum value. Returns `None` for no service or for a value
/// that the enum does not have.
fn enum_from_pref<T>(
    prefs: Option<&PrefService>,
    pref_name: &str,
    from_i32: fn(i32) -> Option<T>,
) -> Option<T> {
    from_i32(prefs?.get_integer(pref_name))
}

/// `agents::prefs::GetEntryPointPosition`.
pub fn get_entry_point_position(prefs: Option<&PrefService>) -> EntryPointPosition {
    enum_from_pref(
        prefs,
        AGENTS_ENTRY_POINT_POSITION,
        EntryPointPosition::from_i32,
    )
    .unwrap_or(DEFAULT_ENTRY_POINT_POSITION)
}

/// `agents::prefs::GetLeftClickAction`.
pub fn get_left_click_action(prefs: Option<&PrefService>) -> LeftClickAction {
    enum_from_pref(prefs, AGENTS_LEFT_CLICK_ACTION, LeftClickAction::from_i32)
        .unwrap_or(DEFAULT_LEFT_CLICK_ACTION)
}

/// `agents::prefs::GetHoverBehavior`.
pub fn get_hover_behavior(prefs: Option<&PrefService>) -> HoverBehavior {
    enum_from_pref(prefs, AGENTS_HOVER_BEHAVIOR, HoverBehavior::from_i32)
        .unwrap_or(DEFAULT_HOVER_BEHAVIOR)
}

/// `agents::prefs::GetTabIndicatorStyle`.
pub fn get_tab_indicator_style(prefs: Option<&PrefService>) -> TabIndicatorStyle {
    enum_from_pref(
        prefs,
        AGENTS_TAB_INDICATOR_STYLE,
        TabIndicatorStyle::from_i32,
    )
    .unwrap_or(DEFAULT_TAB_INDICATOR_STYLE)
}

/// `agents::prefs::GetFlyoutContent`.
pub fn get_flyout_content(prefs: Option<&PrefService>) -> FlyoutContent {
    enum_from_pref(prefs, AGENTS_FLYOUT_CONTENT, FlyoutContent::from_i32)
        .unwrap_or(DEFAULT_FLYOUT_CONTENT)
}

/// `agents::prefs::GetHoverDelay`: the configured delay, clamped to
/// `[0, MAX_HOVER_DELAY_MS]`.
pub fn get_hover_delay(prefs: Option<&PrefService>) -> TimeDelta {
    let Some(prefs) = prefs else {
        return TimeDelta::from_millis(i64::from(DEFAULT_HOVER_DELAY_MS));
    };
    let delay_ms = prefs
        .get_integer(AGENTS_HOVER_DELAY_MS)
        .clamp(0, MAX_HOVER_DELAY_MS);
    TimeDelta::from_millis(i64::from(delay_ms))
}

/// `agents::prefs::GetDefaultSidePanelRightAligned`: true in right-to-left
/// locales.
pub fn get_default_side_panel_right_aligned() -> bool {
    is_rtl()
}

/// `agents::prefs::IsSidePanelRightAligned`.
pub fn is_side_panel_right_aligned(prefs: Option<&PrefService>) -> bool {
    match prefs {
        Some(prefs) if prefs.has_pref_path(AGENTS_SIDE_PANEL_RIGHT_ALIGNED) => {
            prefs.get_boolean(AGENTS_SIDE_PANEL_RIGHT_ALIGNED)
        }
        _ => get_default_side_panel_right_aligned(),
    }
}

/// `agents::prefs::ShouldShowNotificationCenterButton`.
pub fn should_show_notification_center_button(prefs: Option<&PrefService>) -> bool {
    match prefs {
        Some(prefs) => prefs.get_boolean(AGENTS_SHOW_NOTIFICATION_CENTER_BUTTON),
        None => DEFAULT_SHOW_NOTIFICATION_CENTER_BUTTON,
    }
}

/// `agents::prefs::ShouldShowActuationOverlay`.
pub fn should_show_actuation_overlay(prefs: Option<&PrefService>) -> bool {
    match prefs {
        Some(prefs) => prefs.get_boolean(AGENTS_SHOW_ACTUATION_OVERLAY),
        None => DEFAULT_SHOW_ACTUATION_OVERLAY,
    }
}

/// `agents::prefs::ParseOriginSetting`: parses user input such as
/// `https://example.com`, `localhost:8080/path` or `example.com` into a
/// canonical HTTP(S) origin. Paths, queries and fragments are removed.
pub fn parse_origin_setting(input: &str) -> Option<Origin> {
    let trimmed = chromium_base::strings::trim_ascii_whitespace(input);
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.bytes().any(|byte| byte <= 0x20 || byte == 0x7f) {
        return None;
    }

    let scheme_separator = trimmed.find("://");
    let has_explicit_scheme = scheme_separator.is_some();
    let authority_and_rest = match scheme_separator {
        Some(separator) => &trimmed[separator + 3..],
        None => trimmed,
    };
    let authority_end = authority_and_rest
        .find(['/', '?', '#'])
        .unwrap_or(authority_and_rest.len());
    let authority = &authority_and_rest[..authority_end];
    if authority.is_empty() {
        return None;
    }

    let raw_host: &str;
    if authority.starts_with('[') {
        let close_bracket = authority.find(']')?;
        raw_host = &authority[..=close_bracket];
        if !has_explicit_scheme
            && close_bracket + 1 < authority.len()
            && (authority.as_bytes()[close_bracket + 1] != b':'
                || !is_valid_port_string(&authority[close_bracket + 2..]))
        {
            return None;
        }
    } else if let Some(colon) = authority.find(':') {
        raw_host = &authority[..colon];
        if !has_explicit_scheme && !is_valid_port_string(&authority[colon + 1..]) {
            return None;
        }
    } else {
        raw_host = authority;
    }

    let url = if has_explicit_scheme {
        gurl(trimmed)
    } else {
        gurl(&format!("https://{trimmed}"))
    };

    if !url.is_valid()
        || !url.scheme_is_http_or_https()
        || url.host().is_empty()
        || url.has_username()
        || url.has_password()
    {
        return None;
    }
    let host_is_ip = url.host_is_ip_address(&url_deps());
    let host = std::str::from_utf8(url.host()).ok()?;
    // Shorthand IPv4 literals, such as `12345` or `127.1`, are canonicalized to
    // dotted-quad addresses. They are rejected.
    if host_is_ip && !raw_host.starts_with('[') && raw_host != host {
        return None;
    }
    // Non-DNS-compliant host names, such as `*.bank.com`, are percent-escaped
    // by GURL rather than rejected.
    if !host_is_ip && !is_canonicalized_host_compliant(host) {
        return None;
    }
    if !has_explicit_scheme
        && !host_is_ip
        && host != "localhost"
        && (!host.contains('.')
            || host.starts_with('.')
            || host.ends_with('.')
            || host.contains(".."))
    {
        return None;
    }

    let origin = origin_of(&url);
    if !is_valid_http_or_https_origin(&origin) {
        return None;
    }
    Some(origin)
}

/// `agents::prefs::GetAlwaysAllowedOrigins`: the allowed origins, without those
/// that are also disallowed. Empty when there are no prefs.
pub fn get_always_allowed_origins(prefs: Option<&PrefService>) -> Vec<Origin> {
    let allowed = read_origin_list_pref(prefs, AGENTS_ALWAYS_ALLOWED_ORIGINS);
    if allowed.is_empty() {
        return allowed;
    }
    let disallowed = get_always_disallowed_origins(prefs);
    if disallowed.is_empty() {
        return allowed;
    }
    let disallowed: BTreeSet<Vec<u8>> = disallowed.iter().map(Origin::serialize).collect();
    allowed
        .into_iter()
        .filter(|origin| !disallowed.contains(&origin.serialize()))
        .collect()
}

/// `agents::prefs::GetAlwaysDisallowedOrigins`.
pub fn get_always_disallowed_origins(prefs: Option<&PrefService>) -> Vec<Origin> {
    read_origin_list_pref(prefs, AGENTS_ALWAYS_DISALLOWED_ORIGINS)
}

/// `agents::prefs::IsOriginAlwaysAllowed`.
pub fn is_origin_always_allowed(prefs: Option<&PrefService>, origin: &Origin) -> bool {
    if !is_valid_http_or_https_origin(origin) {
        return false;
    }
    get_always_allowed_origins(prefs).contains(origin)
}

/// `agents::prefs::IsOriginAlwaysDisallowed`.
pub fn is_origin_always_disallowed(prefs: Option<&PrefService>, origin: &Origin) -> bool {
    if !is_valid_http_or_https_origin(origin) {
        return false;
    }
    get_always_disallowed_origins(prefs).contains(origin)
}

/// `agents::prefs::AddAlwaysAllowedOrigin`. Returns false, without changing
/// prefs, when there are no prefs or the origin is not an HTTP(S) origin.
pub fn add_always_allowed_origin(prefs: Option<&PrefService>, origin: &Origin) -> bool {
    let Some(prefs) = prefs else {
        return false;
    };
    if !is_valid_http_or_https_origin(origin) {
        return false;
    }
    remove_origin_from_list_pref(prefs, AGENTS_ALWAYS_DISALLOWED_ORIGINS, origin);
    add_origin_to_list_pref(prefs, AGENTS_ALWAYS_ALLOWED_ORIGINS, origin);
    true
}

/// `agents::prefs::RemoveAlwaysAllowedOrigin`.
pub fn remove_always_allowed_origin(prefs: Option<&PrefService>, origin: &Origin) {
    if let Some(prefs) = prefs {
        remove_origin_from_list_pref(prefs, AGENTS_ALWAYS_ALLOWED_ORIGINS, origin);
    }
}

/// `agents::prefs::AddAlwaysDisallowedOrigin`. Returns false, without changing
/// prefs, when there are no prefs or the origin is not an HTTP(S) origin.
pub fn add_always_disallowed_origin(prefs: Option<&PrefService>, origin: &Origin) -> bool {
    let Some(prefs) = prefs else {
        return false;
    };
    if !is_valid_http_or_https_origin(origin) {
        return false;
    }
    remove_origin_from_list_pref(prefs, AGENTS_ALWAYS_ALLOWED_ORIGINS, origin);
    add_origin_to_list_pref(prefs, AGENTS_ALWAYS_DISALLOWED_ORIGINS, origin);
    true
}

/// `agents::prefs::RemoveAlwaysDisallowedOrigin`.
pub fn remove_always_disallowed_origin(prefs: Option<&PrefService>, origin: &Origin) {
    if let Some(prefs) = prefs {
        remove_origin_from_list_pref(prefs, AGENTS_ALWAYS_DISALLOWED_ORIGINS, origin);
    }
}

/// `agents::prefs::IsAgentPinned`: true by default.
pub fn is_agent_pinned(prefs: Option<&PrefService>, extension_id: &str) -> bool {
    let Some(prefs) = prefs else {
        return true;
    };
    if extension_id.is_empty() {
        return true;
    }
    !prefs
        .get_list(AGENTS_UNPINNED_EXTENSION_IDS)
        .iter()
        .any(|value| value.as_str() == Some(extension_id))
}

/// `agents::prefs::SetAgentPinned`. Does nothing when there are no prefs or
/// `extension_id` is empty.
pub fn set_agent_pinned(prefs: Option<&PrefService>, extension_id: &str, pinned: bool) {
    let Some(prefs) = prefs else {
        return;
    };
    if extension_id.is_empty() {
        return;
    }
    if is_agent_pinned(Some(prefs), extension_id) == pinned {
        return;
    }
    ScopedListPrefUpdate::new(prefs, AGENTS_UNPINNED_EXTENSION_IDS).get(|list| {
        if pinned {
            list.retain(|value| value.as_str() != Some(extension_id));
        } else {
            list.push(Value::String(extension_id.to_owned()));
        }
    });
}

/// `agents::prefs::ToggleAgentPinned`.
pub fn toggle_agent_pinned(prefs: Option<&PrefService>, extension_id: &str) {
    let Some(prefs) = prefs else {
        return;
    };
    if extension_id.is_empty() {
        return;
    }
    set_agent_pinned(
        Some(prefs),
        extension_id,
        !is_agent_pinned(Some(prefs), extension_id),
    );
}

#[cfg(test)]
mod tests;
