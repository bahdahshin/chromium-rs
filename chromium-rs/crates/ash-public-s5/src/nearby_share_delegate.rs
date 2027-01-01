// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/nearby_share_delegate.h`: the interface to Quick Share
//! (formerly Nearby Share) for the shelf pod.

use chromium_base::time::TimeTicks;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_share_settings::Visibility;
use ui_base_s1::image_model::VectorIcon;

/// `ash::NearbyShareDelegate`.
pub trait NearbyShareDelegate {
    /// Whether Nearby Share is enabled in the settings app.
    fn is_enabled(&mut self) -> bool;

    /// Enables or disables Quick Share in the settings app.
    fn set_enabled(&mut self, enabled: bool);

    /// Whether the pod button should be visible.
    fn is_pod_button_visible(&mut self) -> bool;

    /// The current high visibility state from the NearbySharingService.
    fn is_high_visibility_on(&mut self) -> bool;

    /// Whether onboarding is complete.
    fn is_onboarding_complete(&mut self) -> bool;

    /// Whether `enable_high_visibility` was called and the request has not
    /// concluded yet.
    fn is_enable_high_visibility_request_active(&self) -> bool;

    /// If high visibility is on, the time when it is turned off. Any value may
    /// be returned if high visibility is off.
    fn high_visibility_shutoff_time(&self) -> TimeTicks;

    /// Requests that high visibility be turned on.
    fn enable_high_visibility(&mut self);

    /// Requests that high visibility be turned off.
    fn disable_high_visibility(&mut self);

    /// Opens the Nearby Share settings page.
    fn show_nearby_share_settings(&self);

    /// Opens the Nearby Share onboarding page in the settings app.
    fn show_onboarding_page(&self);

    /// The icon for Nearby Share. `on_icon` false returns the icon for when the
    /// feature is off.
    fn get_icon(&self, on_icon: bool) -> &VectorIcon;

    /// The feature name for the placeholder strings, or empty.
    fn get_placeholder_feature_name(&self) -> Vec<u16>;

    /// The device's current visibility.
    fn get_visibility(&self) -> Visibility;

    /// Sets the device's visibility.
    fn set_visibility(&mut self, visibility: Visibility);
}
