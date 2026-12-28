// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/editor_menu/public/cpp/editor_consent_status.{h,cc}`.

/// `EditorConsentStatus`: the status of the consent that the user gives before
/// the feature is shown. The integer values are saved in the pref storage, so
/// they are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum EditorConsentStatus {
    /// The user agreed by pressing "Yes/Agree" in all dialogs of the consent
    /// window.
    Approved = 0,
    /// The user disagreed by pressing "No/Disagree" in a dialog of the consent
    /// window.
    Declined = 1,
    /// Invalid state of the consent result.
    Invalid = 2,
    /// No explicit consent to use the feature has been received yet.
    Pending = 3,
    /// No request has been sent to users to collect their consent.
    Unset = 4,
}

/// `GetConsentStatusFromInteger`. The invalid values are treated as
/// [`EditorConsentStatus::Unset`]. The C++ code logs them, which is not ported.
///
/// `Invalid` is not a value that this function returns, as in C++: the C++
/// switch has no case for it, so it is treated as unset too.
pub fn get_consent_status_from_integer(status_value: i32) -> EditorConsentStatus {
    match status_value {
        v if v == EditorConsentStatus::Unset as i32 => EditorConsentStatus::Unset,
        v if v == EditorConsentStatus::Approved as i32 => EditorConsentStatus::Approved,
        v if v == EditorConsentStatus::Declined as i32 => EditorConsentStatus::Declined,
        v if v == EditorConsentStatus::Pending as i32 => EditorConsentStatus::Pending,
        // For any of the invalid states, treat the consent status as unset.
        _ => EditorConsentStatus::Unset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each saved value gives its status, and any other value gives unset.
    #[test]
    fn values_map_to_statuses() {
        assert_eq!(
            get_consent_status_from_integer(0),
            EditorConsentStatus::Approved
        );
        assert_eq!(
            get_consent_status_from_integer(1),
            EditorConsentStatus::Declined
        );
        assert_eq!(
            get_consent_status_from_integer(3),
            EditorConsentStatus::Pending
        );
        assert_eq!(
            get_consent_status_from_integer(4),
            EditorConsentStatus::Unset
        );
        assert_eq!(
            get_consent_status_from_integer(2),
            EditorConsentStatus::Unset
        );
        assert_eq!(
            get_consent_status_from_integer(-1),
            EditorConsentStatus::Unset
        );
        assert_eq!(
            get_consent_status_from_integer(5),
            EditorConsentStatus::Unset
        );
    }
}
