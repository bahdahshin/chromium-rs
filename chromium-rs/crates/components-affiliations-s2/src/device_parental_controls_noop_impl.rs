// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/device_parental_controls_noop_impl.h`
//! and `.cc`.

use chromium_base::observers::CallbackList;
use components_performance_manager_s1::device_parental_controls::DeviceParentalControls;

/// `DeviceParentalControlsNoOpImpl`: a device without parental controls. Every
/// query answers false.
#[derive(Default)]
pub struct DeviceParentalControlsNoOpImpl {
    subscriber_list: CallbackList<dyn DeviceParentalControls>,
}

impl DeviceParentalControls for DeviceParentalControlsNoOpImpl {
    fn is_web_filtering_enabled(&self) -> bool {
        false
    }

    fn is_incognito_mode_disabled(&self) -> bool {
        false
    }

    fn is_safe_search_forced(&self) -> bool {
        false
    }

    fn is_enabled(&self) -> bool {
        false
    }

    fn subscriber_list(&self) -> &CallbackList<dyn DeviceParentalControls> {
        &self.subscriber_list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_controls_are_off() {
        let controls = DeviceParentalControlsNoOpImpl::default();
        assert!(!controls.is_web_filtering_enabled());
        assert!(!controls.is_incognito_mode_disabled());
        assert!(!controls.is_safe_search_forced());
        assert!(!controls.is_enabled());
    }
}
