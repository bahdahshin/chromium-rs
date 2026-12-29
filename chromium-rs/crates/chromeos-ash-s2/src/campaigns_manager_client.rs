// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/growth/campaigns_manager_client.h`.
//!
//! This file is an interface only. The implementation is not in this crate.
//!
//! `base::i18n::LanguageTag` is not in `chromium-base`. The locale methods return
//! its string form, which is what the C++ `GetString()` gives.

use std::collections::BTreeMap;
use std::path::PathBuf;

use components_update_client_s1::version::Version;
use components_user_manager_s1::account_id::AccountId;

use crate::action_performer::{ActionPerformer, ActionType};

/// `CampaignComponentLoadedCallback`: receives the path of the campaigns component
/// file, or `None`.
pub type CampaignComponentLoadedCallback = Box<dyn FnOnce(Option<PathBuf>)>;

/// `OnTrackerInitializedCallback`: receives whether the tracker was initialized.
pub type OnTrackerInitializedCallback = Box<dyn FnOnce(bool)>;

/// `growth::ActionMap`: one performer per action type.
pub type ActionMap = BTreeMap<ActionType, Box<dyn ActionPerformer>>;

/// `growth::CampaignsManagerClient`.
pub trait CampaignsManagerClient {
    /// Loads the campaigns component, then calls `callback` with its path.
    fn load_campaigns_component(&mut self, callback: CampaignComponentLoadedCallback);

    /// Adds a callback that runs when the tracker is initialized.
    fn add_on_tracker_initialized_callback(&mut self, callback: OnTrackerInitializedCallback);

    /// Sets the account of the active user, so that the client can find the
    /// per-user services. It is empty when there is no active user.
    fn set_active_account_id(&mut self, account_id: &AccountId);

    /// Whether the device is in demo mode.
    fn is_device_in_demo_mode(&self) -> bool;

    /// Whether the device is a feature aware device.
    fn is_feature_aware_device(&self) -> bool;

    /// Whether the app icon is on the shelf.
    fn is_app_icon_on_shelf(&self, app_id: &str) -> bool;

    /// The application locale, as its language tag string.
    fn get_application_locale(&self) -> &str;

    /// The locale that the user selected.
    fn get_user_locale(&self) -> &str;

    /// The country code that is stored for this client. It is lower-case ISO 3166-1
    /// alpha-2, such as `us`, `br` or `in`.
    fn get_country_code(&self) -> String;

    /// The version of the demo mode app component.
    fn get_demo_mode_app_version(&self) -> &Version;

    /// Builds the implementations of the actions of the Growth framework.
    fn get_campaigns_actions(&mut self) -> ActionMap;

    /// Registers a synthetic field trial for the current session.
    fn register_synthetic_field_trial(&self, trial_name: &str, group_name: &str);

    /// Proxy to the Feature Engagement `ClearConfig`.
    fn clear_config(&mut self, params: &BTreeMap<String, String>);

    /// Proxy to the Feature Engagement `RecordEvent`.
    fn record_event(&mut self, event: &str, trigger_campaigns: bool);

    /// Proxy to the Feature Engagement `WouldTriggerHelpUI`.
    fn would_trigger_help_ui(&mut self, params: &BTreeMap<String, String>) -> bool;

    /// Records the impression events of a campaign and group.
    fn record_impression_events(&mut self, campaign_id: i32, group_id: Option<i32>);
}
