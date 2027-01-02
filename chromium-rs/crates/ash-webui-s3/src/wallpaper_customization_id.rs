// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/wallpaper/wallpaper_utils/wallpaper_customization_id.{h,cc}`.
//!
//! The C++ reads the singleton `StatisticsProvider::GetInstance()`. Here the
//! caller passes that instance, as `chromeos_ash_s15::statistics_provider`
//! gives it.

use chromeos_ash_s15::statistics_provider::{StatisticsProvider, CUSTOMIZATION_ID_KEY};

/// `base::OnceCallback<void(std::optional<std::string_view>)>`.
pub type CustomizationIdCallback = Box<dyn FnOnce(Option<&str>)>;

/// `ash::GetCustomizationId`: calls `callback` with the customization id once
/// the machine statistics are loaded. The callback gets `None` when the
/// statistic is not set.
pub fn get_customization_id(
    provider: &'static dyn StatisticsProvider,
    get_customization_id_callback: CustomizationIdCallback,
) {
    provider.schedule_on_machine_statistics_loaded(Box::new(move || {
        get_customization_id_callback(provider.get_machine_statistic(CUSTOMIZATION_ID_KEY));
    }));
}
