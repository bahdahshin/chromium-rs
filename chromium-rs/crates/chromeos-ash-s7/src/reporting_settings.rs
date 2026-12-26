// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/reporting_settings.h`: the
//! interface that reads the metrics reporting settings.
//!
//! ## Differences from the C++
//! - The C++ `base::ListValue**` out parameter becomes `&mut Option<&List>`,
//!   with `List` the `base::Value` list of `chromium_base`.
//! - The C++ `base::RepeatingClosure` and `base::OnceClosure` become
//!   `Box<dyn Fn()>` and `Box<dyn FnOnce()>`.
//! - The C++ virtual destructor is the Rust `Drop` of the implementation, so
//!   it has no method here.

use chromium_base::observers::Subscription;
use chromium_base::value::List;

/// `reporting::ReportingSettings`.
pub trait ReportingSettings {
    /// `AddSettingsObserver(path, callback)`: `callback` runs when the setting at
    /// `path` changes. It is removed when the returned subscription is dropped.
    fn add_settings_observer(&self, path: &str, callback: Box<dyn Fn()>) -> Subscription;

    /// `PrepareTrustedValues(callback)`: returns `true` if the settings values are
    /// trusted, and `false` otherwise. The trust check follows
    /// `CrosSettings::PrepareTrustedValues`.
    fn prepare_trusted_values(&self, callback: Box<dyn FnOnce()>) -> bool;

    /// `GetBoolean(path, out_value)`: writes the value and returns `true` if the
    /// path is valid. Otherwise `out_value` is not changed and `false` is returned.
    fn get_boolean(&self, path: &str, out_value: &mut bool) -> bool;

    /// `GetInteger(path, out_value)`: as `get_boolean`, for an integer.
    fn get_integer(&self, path: &str, out_value: &mut i32) -> bool;

    /// `GetList(path, out_value)`: as `get_boolean`, for a list.
    fn get_list<'a>(&'a self, path: &str, out_value: &mut Option<&'a List>) -> bool;

    /// `GetReportingEnabled(path, out_value)`: whether reporting is enabled. The
    /// allowed setting types are defined by the implementation.
    fn get_reporting_enabled(&self, path: &str, out_value: &mut bool) -> bool;
}
