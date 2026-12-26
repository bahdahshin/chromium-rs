// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/shared_preferences_delegate.h`.

/// `password_manager::SharedPreferencesDelegate`: a wrapper for reading and
/// writing credentials in shared preferences.
pub trait SharedPreferencesDelegate {
    /// Gets the credentials as serialized JSON. `default_value` is returned
    /// when nothing is stored.
    fn get_credentials(&mut self, default_value: &str) -> String;

    /// Writes the credentials as serialized JSON.
    fn set_credentials(&mut self, value: &str);
}
