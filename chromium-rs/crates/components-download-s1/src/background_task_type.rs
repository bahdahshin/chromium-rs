// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/unexportable_keys/background_task_type.h` and `.cc`.

/// `unexportable_keys::BackgroundTaskType`: the operations that run on the
/// background task runner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundTaskType {
    GetAllKeys,
    GenerateKey,
    FromWrappedKey,
    Sign,
    DeleteKeys,
    DeleteAllKeys,
    GenerateAttestationKey,
    FromWrappedAttestationKey,
    Certify,
    SignWithAttestationKey,
}

/// `GetBackgroundTaskTypeSuffixForHistograms()`: the suffix that a histogram
/// name gets for an operation, including the leading dot.
pub fn get_background_task_type_suffix_for_histograms(
    task_type: BackgroundTaskType,
) -> &'static str {
    match task_type {
        BackgroundTaskType::GetAllKeys => ".GetAllKeys",
        BackgroundTaskType::GenerateKey => ".GenerateKey",
        BackgroundTaskType::FromWrappedKey => ".FromWrappedKey",
        BackgroundTaskType::Sign => ".Sign",
        BackgroundTaskType::DeleteKeys => ".DeleteKeys",
        BackgroundTaskType::DeleteAllKeys => ".DeleteAllKeys",
        BackgroundTaskType::GenerateAttestationKey => ".GenerateAttestationKey",
        BackgroundTaskType::FromWrappedAttestationKey => ".FromWrappedAttestationKey",
        BackgroundTaskType::Certify => ".Certify",
        BackgroundTaskType::SignWithAttestationKey => ".SignWithAttestationKey",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffixes() {
        assert_eq!(
            get_background_task_type_suffix_for_histograms(BackgroundTaskType::Sign),
            ".Sign"
        );
        assert_eq!(
            get_background_task_type_suffix_for_histograms(
                BackgroundTaskType::SignWithAttestationKey
            ),
            ".SignWithAttestationKey"
        );
        assert_eq!(
            get_background_task_type_suffix_for_histograms(BackgroundTaskType::GetAllKeys),
            ".GetAllKeys"
        );
    }
}
